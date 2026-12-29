//! Local playlists.

use rusqlite::{params, Connection, Result};
use serde::Serialize;

use crate::{library::Library, videos::Video};

#[derive(Debug, Serialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub count: u32,
    /// The first video, whose thumbnail stands for the playlist.
    pub cover: Option<String>,
    /// The square picture of that video, if it is a song.
    pub picture: Option<String>,
    pub music: bool,
}

fn append(connection: &Connection, playlist: i64, video: &Video) -> Result<usize> {
    connection.execute(
        "INSERT INTO playlist_videos
             (playlist_id, video_id, position, title, channel, channel_id, duration, published, cover)
         SELECT ?1, ?2, coalesce(max(position), 0) + 1, nullif(?3, ''), ?4, ?5, ?6, ?7, ?8
         FROM playlist_videos WHERE playlist_id = ?1
         ON CONFLICT DO NOTHING",
        params![
            playlist,
            video.id,
            video.title,
            video.channel,
            video.channel_id,
            video.duration,
            video.published,
            video.cover
        ],
    )
}

impl Library {
    /// The playlists of ChompyMusic, or all others.
    pub fn playlists(&self, music: bool) -> Result<Vec<Playlist>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT id, name,
                 (SELECT count(*) FROM playlist_videos WHERE playlist_id = id),
                 (SELECT video_id FROM playlist_videos WHERE playlist_id = id
                  ORDER BY position LIMIT 1),
                 (SELECT cover FROM playlist_videos WHERE playlist_id = id
                  ORDER BY position LIMIT 1)
             FROM playlists WHERE music = ?1 ORDER BY name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([music], |row| {
            Ok(Playlist {
                id: row.get(0)?,
                name: row.get(1)?,
                count: row.get(2)?,
                cover: row.get(3)?,
                picture: row.get(4)?,
                music,
            })
        })?;
        rows.collect()
    }

    pub fn create_playlist(&self, name: &str, music: bool) -> Result<i64> {
        let connection = self.0.lock().unwrap();
        connection.execute(
            "INSERT INTO playlists (name, music) VALUES (?1, ?2)",
            params![name, music],
        )?;
        Ok(connection.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE playlists SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    /// Moves a playlist to ChompyMusic or back.
    pub fn move_playlist(&self, id: i64, music: bool) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE playlists SET music = ?2 WHERE id = ?1",
            params![id, music],
        )?;
        Ok(())
    }

    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        let connection = self.0.lock().unwrap();
        connection.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Videos whose title is not known have an empty one.
    pub fn playlist_videos(&self, id: i64) -> Result<Vec<Video>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT video_id, coalesce(title, ''), channel, channel_id, duration, published, cover
             FROM playlist_videos WHERE playlist_id = ?1 ORDER BY position",
        )?;
        let rows = statement.query_map([id], |row| {
            Ok(Video {
                id: row.get(0)?,
                title: row.get(1)?,
                channel: row.get(2)?,
                channel_id: row.get(3)?,
                duration: row.get(4)?,
                live: false,
                published: row.get(5)?,
                cover: row.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn playlists_with(&self, video_id: &str) -> Result<Vec<i64>> {
        let connection = self.0.lock().unwrap();
        let mut statement =
            connection.prepare("SELECT playlist_id FROM playlist_videos WHERE video_id = ?1")?;
        let rows = statement.query_map([video_id], |row| row.get(0))?;
        rows.collect()
    }

    /// Appends the video, unless the playlist already contains it.
    pub fn add_to_playlist(&self, id: i64, video: &Video) -> Result<()> {
        append(&self.0.lock().unwrap(), id, video)?;
        Ok(())
    }

    pub fn remove_from_playlist(&self, id: i64, video_id: &str) -> Result<()> {
        self.0.lock().unwrap().execute(
            "DELETE FROM playlist_videos WHERE playlist_id = ?1 AND video_id = ?2",
            params![id, video_id],
        )?;
        Ok(())
    }

    /// Creates the playlist or extends the one with the same name.
    /// Returns how many videos were new.
    pub fn import_playlist(&self, name: &str, video_ids: &[String]) -> Result<usize> {
        let mut connection = self.0.lock().unwrap();
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO playlists (name, music) VALUES (?1, 0) ON CONFLICT DO NOTHING",
            [name],
        )?;
        let id = transaction.query_row(
            "SELECT id FROM playlists WHERE name = ?1 AND music = 0",
            [name],
            |row| row.get(0),
        )?;
        let mut added = 0;
        for video_id in video_ids {
            let video = Video {
                id: video_id.clone(),
                title: String::new(),
                channel: None,
                channel_id: None,
                duration: None,
                live: false,
                published: None,
                cover: None,
            };
            added += append(&transaction, id, &video)?;
        }
        transaction.commit()?;
        Ok(added)
    }

    /// Videos of a playlist that nobody looked up yet.
    pub fn untitled_videos(&self, id: i64, limit: u32) -> Result<Vec<String>> {
        let connection = self.0.lock().unwrap();
        let mut statement = connection.prepare(
            "SELECT video_id FROM playlist_videos
             WHERE playlist_id = ?1 AND title IS NULL ORDER BY position LIMIT ?2",
        )?;
        let rows = statement.query_map([id, limit.into()], |row| row.get(0))?;
        rows.collect()
    }

    /// Fills in a video in all playlists. An empty title marks it as unavailable.
    pub fn describe_video(&self, id: &str, title: &str, channel: Option<&str>) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE playlist_videos SET title = ?2, channel = coalesce(?3, channel)
             WHERE video_id = ?1 AND title IS NULL",
            params![id, title, channel],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> Library {
        Library::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn ids(library: &Library, playlist: i64) -> Vec<String> {
        let videos = library.playlist_videos(playlist).unwrap();
        videos.into_iter().map(|video| video.id).collect()
    }

    #[test]
    fn imports_again_without_duplicates() {
        let library = library();
        let videos = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        assert_eq!(library.import_playlist("Mix", &videos(&["b", "a"])), Ok(2));
        assert_eq!(library.import_playlist("Mix", &videos(&["a", "c"])), Ok(1));
        let playlists = library.playlists(false).unwrap();
        assert_eq!((playlists.len(), playlists[0].count), (1, 3));
        assert_eq!(playlists[0].cover.as_deref(), Some("b"));
        assert_eq!(ids(&library, playlists[0].id), ["b", "a", "c"]);
    }

    #[test]
    fn looks_up_each_video_once() {
        let library = library();
        library
            .import_playlist("Mix", &["a".into(), "b".into()])
            .unwrap();
        let id = library.playlists(false).unwrap()[0].id;
        library
            .describe_video("a", "Title", Some("Someone"))
            .unwrap();
        library.describe_video("b", "", None).unwrap();
        assert!(library.untitled_videos(id, 10).unwrap().is_empty());
        assert_eq!(library.playlist_videos(id).unwrap()[0].title, "Title");
    }

    #[test]
    fn keeps_music_apart() {
        let library = library();
        let video = library.create_playlist("Mix", false).unwrap();
        let music = library.create_playlist("Mix", true).unwrap();
        library.import_playlist("Mix", &["a".into()]).unwrap();
        assert_eq!(ids(&library, video), ["a"]);
        assert!(ids(&library, music).is_empty());
        assert_eq!(library.playlists(true).unwrap()[0].id, music);
        assert!(library.move_playlist(video, true).is_err());
        library.rename_playlist(video, "Old mix").unwrap();
        library.move_playlist(video, true).unwrap();
        assert_eq!(library.playlists(true).unwrap().len(), 2);
        assert!(library.playlists(false).unwrap().is_empty());
        assert_eq!(ids(&library, video), ["a"]);
    }

    #[test]
    fn edits_playlists() {
        let library = library();
        let id = library.create_playlist("One", false).unwrap();
        assert!(library.create_playlist("One", false).is_err());
        library.rename_playlist(id, "Two").unwrap();
        library.import_playlist("Two", &["a".into()]).unwrap();
        assert_eq!(library.playlists_with("a").unwrap(), [id]);
        library.remove_from_playlist(id, "a").unwrap();
        assert!(ids(&library, id).is_empty());
        library.import_playlist("Two", &["a".into()]).unwrap();
        library.delete_playlist(id).unwrap();
        assert!(library.playlists_with("a").unwrap().is_empty());
    }
}
