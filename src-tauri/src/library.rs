//! Subscriptions and their videos, stored in one local database file.
//! Playlists live in the same file, see `playlists.rs`.

use std::{path::Path, sync::Mutex};

use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};

use crate::videos::Video;

const FEED_LENGTH: u32 = 200;

/// Each entry upgrades the database by one version. Never change an existing one.
const MIGRATIONS: [&str; 5] = [
    "
    CREATE TABLE channels (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL
    ) STRICT;
    CREATE TABLE videos (
        id TEXT PRIMARY KEY,
        channel_id TEXT NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
        title TEXT NOT NULL,
        published INTEGER NOT NULL,
        duration REAL,
        live INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX videos_by_date ON videos (published DESC);
    CREATE INDEX videos_by_channel ON videos (channel_id);
",
    "
    ALTER TABLE channels ADD COLUMN avatar TEXT;
    CREATE TABLE playlists (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE
    ) STRICT;
    -- An imported video starts without a title. An empty title means there is none to find.
    CREATE TABLE playlist_videos (
        playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
        video_id TEXT NOT NULL,
        position INTEGER NOT NULL,
        title TEXT,
        channel TEXT,
        channel_id TEXT,
        duration REAL,
        published INTEGER,
        PRIMARY KEY (playlist_id, video_id)
    ) STRICT;
    CREATE INDEX playlist_videos_by_video ON playlist_videos (video_id);
",
    "
    -- When a lookup last found that the channel does not exist any more.
    ALTER TABLE channels ADD COLUMN gone_at INTEGER;
    -- Only filled while recommendations are turned on.
    CREATE TABLE history (
        video_id TEXT PRIMARY KEY,
        title TEXT NOT NULL,
        channel TEXT,
        channel_id TEXT,
        watched_at INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE searches (
        query TEXT PRIMARY KEY,
        searched_at INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE recommendations (
        position INTEGER PRIMARY KEY,
        video TEXT NOT NULL
    ) STRICT;
",
    "
    CREATE TABLE downloads (
        video_id TEXT PRIMARY KEY,
        video TEXT NOT NULL
    ) STRICT;
    -- Size and date tell whether a file is still the same.
    CREATE TABLE previews (
        file TEXT PRIMARY KEY,
        size INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        duration REAL,
        picture TEXT NOT NULL
    ) STRICT;
",
    // Changing what is unique takes new tables. Their videos are copied before the old
    // playlists go, because those take theirs with them.
    "
    -- Music has playlists, a history and suggestions of its own.
    CREATE TABLE new_playlists (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        music INTEGER NOT NULL,
        UNIQUE (name, music)
    ) STRICT;
    INSERT INTO new_playlists SELECT id, name, 0 FROM playlists;
    CREATE TABLE new_playlist_videos (
        playlist_id INTEGER NOT NULL REFERENCES new_playlists (id) ON DELETE CASCADE,
        video_id TEXT NOT NULL,
        position INTEGER NOT NULL,
        title TEXT,
        channel TEXT,
        channel_id TEXT,
        duration REAL,
        published INTEGER,
        cover TEXT,
        PRIMARY KEY (playlist_id, video_id)
    ) STRICT;
    INSERT INTO new_playlist_videos
        SELECT playlist_id, video_id, position, title, channel, channel_id, duration, published, NULL
        FROM playlist_videos;
    DROP TABLE playlist_videos;
    DROP TABLE playlists;
    ALTER TABLE new_playlists RENAME TO playlists;
    ALTER TABLE new_playlist_videos RENAME TO playlist_videos;
    CREATE INDEX playlist_videos_by_video ON playlist_videos (video_id);

    CREATE TABLE new_history (
        video_id TEXT NOT NULL,
        music INTEGER NOT NULL,
        title TEXT NOT NULL,
        channel TEXT,
        channel_id TEXT,
        duration REAL,
        cover TEXT,
        watched_at INTEGER NOT NULL,
        PRIMARY KEY (video_id, music)
    ) STRICT;
    INSERT INTO new_history
        SELECT video_id, 0, title, channel, channel_id, NULL, NULL, watched_at FROM history;
    DROP TABLE history;
    ALTER TABLE new_history RENAME TO history;

    CREATE TABLE new_searches (
        query TEXT NOT NULL,
        music INTEGER NOT NULL,
        searched_at INTEGER NOT NULL,
        PRIMARY KEY (query, music)
    ) STRICT;
    INSERT INTO new_searches SELECT query, 0, searched_at FROM searches;
    DROP TABLE searches;
    ALTER TABLE new_searches RENAME TO searches;

    CREATE TABLE new_recommendations (
        music INTEGER NOT NULL,
        position INTEGER NOT NULL,
        video TEXT NOT NULL,
        PRIMARY KEY (music, position)
    ) STRICT;
    INSERT INTO new_recommendations SELECT 0, position, video FROM recommendations;
    DROP TABLE recommendations;
    ALTER TABLE new_recommendations RENAME TO recommendations;

    CREATE TABLE new_downloads (
        video_id TEXT NOT NULL,
        music INTEGER NOT NULL,
        video TEXT NOT NULL,
        PRIMARY KEY (video_id, music)
    ) STRICT;
    INSERT INTO new_downloads SELECT video_id, 0, video FROM downloads;
    DROP TABLE downloads;
    ALTER TABLE new_downloads RENAME TO downloads;
",
];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    /// The channel picture as a data address, once it is known.
    #[serde(default)]
    pub avatar: Option<String>,
    /// Whether the channel was deleted or blocked.
    #[serde(default)]
    pub gone: bool,
}

pub struct Library(pub(crate) Mutex<Connection>);

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub(crate) fn prepare(mut connection: Connection) -> Result<Self> {
        connection.pragma_update(None, "foreign_keys", true)?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (number, migration) in (1u32..).zip(MIGRATIONS).skip(version as usize) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(migration)?;
            transaction.pragma_update(None, "user_version", number)?;
            transaction.commit()?;
        }
        Ok(Self(Mutex::new(connection)))
    }

    pub fn subscribe(&self, channel: &Channel) -> Result<()> {
        self.subscribe_all(std::slice::from_ref(channel))
    }

    pub fn subscribe_all(&self, channels: &[Channel]) -> Result<()> {
        let mut connection = self.0.lock().unwrap();
        let transaction = connection.transaction()?;
        for channel in channels {
            transaction.execute(
                "INSERT INTO channels (id, name) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name",
                params![channel.id, channel.name],
            )?;
        }
        transaction.commit()
    }

    /// Also removes the channel's videos from the feed.
    pub fn unsubscribe(&self, channel_id: &str) -> Result<()> {
        let connection = self.0.lock().unwrap();
        connection.execute("DELETE FROM channels WHERE id = ?1", [channel_id])?;
        Ok(())
    }

    pub fn channels(&self) -> Result<Vec<Channel>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection
            .prepare("SELECT id, name, avatar, gone_at IS NOT NULL FROM channels ORDER BY name COLLATE NOCASE")?;
        let rows = statement.query_map([], |row| {
            Ok(Channel {
                id: row.get(0)?,
                name: row.get(1)?,
                avatar: row.get(2)?,
                gone: row.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn set_avatar(&self, channel_id: &str, avatar: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE channels SET avatar = ?2, gone_at = NULL WHERE id = ?1",
            [channel_id, avatar],
        )?;
        Ok(())
    }

    pub fn mark_gone(&self, channel_id: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE channels SET gone_at = unixepoch() WHERE id = ?1",
            [channel_id],
        )?;
        Ok(())
    }

    /// Channels without a stored picture. Missing ones are looked up again after a week.
    pub fn without_avatar(&self) -> Result<Vec<String>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT id FROM channels
             WHERE coalesce(avatar, '') NOT LIKE 'data:%'
                 AND coalesce(gone_at, 0) < unixepoch() - 7 * 86400
             ORDER BY name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect()
    }

    /// Adds new videos and updates known ones. Rough dates never replace known ones.
    pub fn store(&self, channel_id: &str, videos: &[Video], exact_dates: bool) -> Result<()> {
        let mut connection = self.0.lock().unwrap();
        let transaction = connection.transaction()?;
        for video in videos {
            let Some(published) = video.published else {
                continue;
            };
            // The channel may have been removed while its videos were loading.
            transaction.execute(
                "INSERT INTO videos (id, channel_id, title, published, duration, live)
                 SELECT ?1, id, ?3, ?4, ?5, ?6 FROM channels WHERE id = ?2
                 ON CONFLICT (id) DO UPDATE SET
                     title = excluded.title,
                     published = iif(?7, excluded.published, published),
                     duration = coalesce(excluded.duration, duration),
                     live = excluded.live",
                params![
                    video.id,
                    channel_id,
                    video.title,
                    published,
                    video.duration,
                    video.live,
                    exact_dates
                ],
            )?;
        }
        transaction.commit()
    }

    /// The newest videos of one or all subscriptions, newest first.
    pub fn feed(&self, channel_id: Option<&str>) -> Result<Vec<Video>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT videos.id, title, name, channel_id, duration, live, published
             FROM videos JOIN channels ON channels.id = channel_id
             WHERE ?1 IS NULL OR channel_id = ?1
             ORDER BY published DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![channel_id, FEED_LENGTH], |row| {
            Ok(Video {
                id: row.get(0)?,
                title: row.get(1)?,
                channel: row.get(2)?,
                channel_id: row.get(3)?,
                duration: row.get(4)?,
                live: row.get(5)?,
                published: row.get(6)?,
                cover: None,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, published: i64) -> Video {
        Video {
            id: id.into(),
            title: format!("Video {id}"),
            channel: None,
            channel_id: None,
            duration: None,
            live: false,
            published: Some(published),
            cover: None,
        }
    }

    fn library() -> Library {
        let library = Library::prepare(Connection::open_in_memory().unwrap()).unwrap();
        for (id, name) in [("UCb", "beta"), ("UCa", "Alpha")] {
            library
                .subscribe(&Channel {
                    id: id.into(),
                    name: name.into(),
                    avatar: None,
                    gone: false,
                })
                .unwrap();
        }
        library
    }

    #[test]
    fn sorts_the_feed_by_date_across_channels() {
        let library = library();
        library
            .store("UCa", &[video("1", 100), video("3", 300)], true)
            .unwrap();
        library.store("UCb", &[video("2", 200)], true).unwrap();
        let ids: Vec<String> = library
            .feed(None)
            .unwrap()
            .into_iter()
            .map(|v| v.id)
            .collect();
        assert_eq!(ids, ["3", "2", "1"]);
        assert_eq!(library.feed(Some("UCb")).unwrap().len(), 1);
        assert_eq!(library.channels().unwrap()[0].name, "Alpha");
    }

    #[test]
    fn keeps_exact_dates_and_known_durations() {
        let library = library();
        library
            .store(
                "UCa",
                &[Video {
                    duration: Some(60.0),
                    ..video("1", 100)
                }],
                false,
            )
            .unwrap();
        library.store("UCa", &[video("1", 123)], true).unwrap();
        library.store("UCa", &[video("1", 999)], false).unwrap();
        let feed = library.feed(None).unwrap();
        assert_eq!(
            (feed[0].published, feed[0].duration),
            (Some(123), Some(60.0))
        );
    }

    #[test]
    fn unsubscribing_removes_the_videos() {
        let library = library();
        library.store("UCa", &[video("1", 100)], true).unwrap();
        library.unsubscribe("UCa").unwrap();
        library.store("UCa", &[video("2", 200)], true).unwrap();
        assert!(library.feed(None).unwrap().is_empty());
        assert_eq!(library.channels().unwrap().len(), 1);
    }

    #[test]
    fn upgrades_a_database_from_the_first_version() {
        let old = Connection::open_in_memory().unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.pragma_update(None, "user_version", 1).unwrap();
        old.execute("INSERT INTO channels VALUES ('UCa', 'Alpha')", [])
            .unwrap();
        let library = Library::prepare(old).unwrap();
        assert_eq!(library.channels().unwrap()[0].avatar, None);
        assert!(library.playlists(false).unwrap().is_empty());
        assert_eq!(library.without_avatar().unwrap(), ["UCa"]);
        library.mark_gone("UCa").unwrap();
        assert!(library.without_avatar().unwrap().is_empty());
        assert!(library.channels().unwrap()[0].gone);
    }

    #[test]
    fn keeps_everything_when_music_arrives() {
        let old = Connection::open_in_memory().unwrap();
        old.pragma_update(None, "foreign_keys", true).unwrap();
        for migration in &MIGRATIONS[..4] {
            old.execute_batch(migration).unwrap();
        }
        old.pragma_update(None, "user_version", 4).unwrap();
        old.execute_batch(
            "INSERT INTO channels (id, name) VALUES ('UCa', 'Alpha');
             INSERT INTO playlists VALUES (7, 'Mix');
             INSERT INTO playlist_videos VALUES (7, 'a', 1, 'Title', 'Alpha', 'UCa', 60.0, 5);
             INSERT INTO playlist_videos VALUES (7, 'b', 2, NULL, NULL, NULL, NULL, NULL);
             INSERT INTO history VALUES ('a', 'Title', 'Alpha', 'UCa', 9);
             INSERT INTO searches VALUES ('query', 9);",
        )
        .unwrap();
        let library = Library::prepare(old).unwrap();
        let playlists = library.playlists(false).unwrap();
        assert_eq!((playlists[0].id, playlists[0].count), (7, 2));
        assert_eq!(library.playlist_videos(7).unwrap()[0].title, "Title");
        assert_eq!(library.untitled_videos(7, 9).unwrap(), ["b"]);
        assert_eq!(library.channels().unwrap().len(), 1);
        assert_eq!(library.history(false, 9).unwrap().len(), 1);
        assert!(library.history(true, 9).unwrap().is_empty());
        library.delete_playlist(7).unwrap();
        assert!(library.playlists_with("a").unwrap().is_empty());
    }
}
