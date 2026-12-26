//! Subscriptions and their videos, stored in one local database file.

use std::{path::Path, sync::Mutex};

use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};

use crate::videos::Video;

const FEED_LENGTH: u32 = 200;

/// Each entry upgrades the database by one version. Never change an existing one.
const MIGRATIONS: [&str; 1] = ["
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
"];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
}

pub struct Library(Mutex<Connection>);

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        connection.pragma_update(None, "foreign_keys", true)?;
        let version: usize =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(migration)?;
            transaction.pragma_update(None, "user_version", index + 1)?;
            transaction.commit()?;
        }
        Ok(Self(Mutex::new(connection)))
    }

    pub fn subscribe(&self, channel: &Channel) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO channels (id, name) VALUES (?1, ?2)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name",
            params![channel.id, channel.name],
        )?;
        Ok(())
    }

    /// Also removes the channel's videos from the feed.
    pub fn unsubscribe(&self, channel_id: &str) -> Result<()> {
        let connection = self.0.lock().unwrap();
        connection.execute("DELETE FROM channels WHERE id = ?1", [channel_id])?;
        Ok(())
    }

    pub fn channels(&self) -> Result<Vec<Channel>> {
        let connection = self.0.lock().unwrap();
        let mut statement =
            connection.prepare("SELECT id, name FROM channels ORDER BY name COLLATE NOCASE")?;
        let rows = statement.query_map([], |row| {
            Ok(Channel {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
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

    /// The newest videos of all subscriptions, newest first.
    pub fn feed(&self) -> Result<Vec<Video>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT videos.id, title, name, channel_id, duration, live, published
             FROM videos JOIN channels ON channels.id = channel_id
             ORDER BY published DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([FEED_LENGTH], |row| {
            Ok(Video {
                id: row.get(0)?,
                title: row.get(1)?,
                channel: row.get(2)?,
                channel_id: row.get(3)?,
                duration: row.get(4)?,
                live: row.get(5)?,
                published: row.get(6)?,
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
        }
    }

    fn library() -> Library {
        let library = Library::prepare(Connection::open_in_memory().unwrap()).unwrap();
        for (id, name) in [("UCb", "beta"), ("UCa", "Alpha")] {
            library
                .subscribe(&Channel {
                    id: id.into(),
                    name: name.into(),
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
        let ids: Vec<String> = library.feed().unwrap().into_iter().map(|v| v.id).collect();
        assert_eq!(ids, ["3", "2", "1"]);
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
        let feed = library.feed().unwrap();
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
        assert!(library.feed().unwrap().is_empty());
        assert_eq!(library.channels().unwrap().len(), 1);
    }
}
