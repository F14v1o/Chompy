//! Reads subscriptions and playlists from a Google Takeout ZIP file.
//!
//! File, folder and column names depend on the language of the account, so
//! tables are recognised by their content. Everything else is ignored.

use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

use serde::Serialize;
use zip::ZipArchive;

use crate::{
    library::{Channel, Library},
    link,
};

/// The tables are small. This keeps a broken file from filling the memory.
const MAX_TABLE_SIZE: u64 = 32 << 20;

#[derive(Default)]
pub struct Export {
    channels: Vec<Channel>,
    /// File name without extension, and video IDs.
    playlists: Vec<(String, Vec<String>)>,
    /// All texts from the overview of playlists. The real titles are among them.
    texts: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Summary {
    channels: usize,
    playlists: usize,
    videos: usize,
}

impl Export {
    /// Large exports come in several files, so this can be called repeatedly.
    pub fn read(&mut self, path: &Path) -> Result<(), String> {
        const BROKEN: &str = "This ZIP file could not be read. Try downloading it again.";
        let file = File::open(path).map_err(|error| error.to_string())?;
        let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|_| BROKEN)?;
        for index in 0..archive.len() {
            let entry = archive.by_index(index).map_err(|_| BROKEN)?;
            let Ok(name) = entry.name().map(|name| name.replace('\\', "/")) else {
                continue;
            };
            let file_name = name.rsplit('/').next().unwrap_or_default();
            let Some((stem, "csv")) = file_name.rsplit_once('.') else {
                continue;
            };
            let stem = stem.to_owned();
            let mut table = Vec::new();
            entry
                .take(MAX_TABLE_SIZE)
                .read_to_end(&mut table)
                .map_err(|_| BROKEN)?;
            self.read_table(&stem, &table);
        }
        Ok(())
    }

    fn read_table(&mut self, stem: &str, table: &[u8]) {
        let mut videos = Vec::new();
        let rows = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(table)
            .into_byte_records()
            .map_while(Result::ok);
        for row in rows {
            let cell = |index: usize| {
                let bytes = row.get(index).unwrap_or_default();
                String::from_utf8_lossy(bytes).trim().to_owned()
            };
            let id = cell(0);
            if link::is_channel_id(&id) && cell(1).contains("/channel/") {
                self.channels.push(Channel {
                    name: cell(2),
                    id,
                    avatar: None,
                    gone: false,
                });
            } else if link::is_video_id(&id) && starts_with_year(&cell(1)) {
                videos.push(id);
            } else if id.starts_with("PL") {
                self.texts.extend((1..row.len()).map(cell));
            }
        }
        if !videos.is_empty() {
            self.playlists.push((stem.to_owned(), videos));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.channels.is_empty() && self.playlists.is_empty()
    }

    /// File names look like "My mix-videos" and lack some characters of the title.
    fn title(&self, stem: &str) -> String {
        let letters = |text: &str| -> String {
            let kept = text.chars().filter(|c| c.is_alphanumeric());
            kept.flat_map(char::to_lowercase).collect()
        };
        let wanted = letters(stem);
        let title = self
            .texts
            .iter()
            .map(|text| (text, letters(text)))
            .filter(|(_, text)| !text.is_empty() && wanted.starts_with(text.as_str()))
            .max_by_key(|(_, text)| text.len());
        if let Some((title, _)) = title {
            return title.clone();
        }
        match stem.rsplit_once(['-', ' ']) {
            Some((title, _)) if !title.trim().is_empty() => title.trim().to_owned(),
            _ => stem.to_owned(),
        }
    }

    /// Adds everything to the library. The numbers count only what was new.
    pub fn save(&self, library: &Library) -> rusqlite::Result<Summary> {
        let known = library.channels()?.len();
        library.subscribe_all(&self.channels)?;
        let mut videos = 0;
        let playlists = library.playlists(false)?.len();
        for (stem, ids) in &self.playlists {
            videos += library.import_playlist(&self.title(stem), ids)?;
        }
        Ok(Summary {
            channels: library.channels()?.len() - known,
            playlists: library.playlists(false)?.len() - playlists,
            videos,
        })
    }
}

/// Every video in a playlist comes with the date it was added.
fn starts_with_year(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 10 && bytes[..4].iter().all(u8::is_ascii_digit) && bytes[4] == b'-'
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use rusqlite::Connection;
    use zip::{write::SimpleFileOptions, ZipWriter};

    use super::*;

    fn read(files: &[(&str, &str)]) -> Export {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        let path = std::env::temp_dir().join(format!(
            "chompy-import-{}-{}.zip",
            std::process::id(),
            files.len()
        ));
        std::fs::write(&path, writer.finish().unwrap().into_inner()).unwrap();
        let mut export = Export::default();
        let result = export.read(&path);
        std::fs::remove_file(&path).unwrap();
        result.unwrap();
        export
    }

    #[test]
    fn imports_an_export_in_any_language() {
        let export = read(&[
            (
                "Takeout/YouTube und YouTube Music/Abos/Abos.csv",
                "Kanal-ID,Kanal-URL,Kanaltitel\n\
                 UCsXVk37bltHxD1rDPwtNM8Q,http://www.youtube.com/channel/UCsXVk37bltHxD1rDPwtNM8Q,\"Kurz, gesagt\"\n",
            ),
            (
                "Takeout/YouTube und YouTube Music/Kanäle/Kanal.csv",
                "Kanal-ID,Land\nUCaaaaaaaaaaaaaaaaaaaaaa,CH\n",
            ),
            (
                "Takeout/YouTube und YouTube Music/Playlists/Playlists.csv",
                "Playlist-ID,Titel (Original),Sichtbarkeit\nPL1,Rock: Best/Of?,Privat\nPL2,Rock,Privat\n",
            ),
            (
                "Takeout/YouTube und YouTube Music/Playlists/Rock_ Best_Of_-Videos.csv",
                "Video-ID,Zeitstempel\n abc_DEF-123,2023-07-17T17:52:49+00:00\nabc_DEF-124,2023-07-17T17:52:49+00:00\n",
            ),
            (
                "Takeout/YouTube und YouTube Music/Playlists/Watch later-videos.csv",
                "Video-ID,Zeitstempel\nabc_DEF-123,2023-07-17T17:52:49+00:00\n",
            ),
            ("Takeout/index.html", "<html>"),
        ]);
        let library = Library::prepare(Connection::open_in_memory().unwrap()).unwrap();
        let summary = |channels, playlists, videos| Summary {
            channels,
            playlists,
            videos,
        };
        assert_eq!(export.save(&library), Ok(summary(1, 2, 3)));
        assert_eq!(export.save(&library), Ok(summary(0, 0, 0)));
        assert_eq!(library.channels().unwrap()[0].name, "Kurz, gesagt");
        let names: Vec<String> = library
            .playlists(false)
            .unwrap()
            .into_iter()
            .map(|playlist| playlist.name)
            .collect();
        assert_eq!(names, ["Rock: Best/Of?", "Watch later"]);
    }

    #[test]
    fn finds_nothing_in_other_files() {
        assert!(read(&[("notes.csv", "a,b\n1,2\n")]).is_empty());
    }
}
