//! The folder with downloaded and own videos.
//!
//! Its content is whatever lies there: files can also be added, renamed or
//! removed with the file manager. Downloads carry the video ID in their name,
//! as in "Title [abc_DEF-123].mp4".

use std::{
    ffi::OsStr,
    fs, io,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

use base64::{prelude::BASE64_STANDARD, Engine};
use rusqlite::{params, OptionalExtension, Result};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::{
    library::Library,
    link,
    tools::{self, Tools},
    videos::Video,
};

pub const EXTENSIONS: [&str; 8] = ["mp4", "mkv", "webm", "mov", "m4v", "avi", "mpg", "ts"];
pub const MUSIC_EXTENSIONS: [&str; 7] = ["m4a", "mp3", "opus", "ogg", "flac", "wav", "aac"];
/// The folder for songs inside the folder.
const MUSIC: &str = "Music";
/// Folders inside the folder are fine, but not endlessly nested ones.
const MAX_DEPTH: usize = 3;

pub struct Folder(pub PathBuf);

/// Sent to the interface like any other video, just with a file.
#[derive(Debug, Serialize)]
pub struct LocalVideo {
    /// Path inside the folder.
    pub file: String,
    #[serde(flatten)]
    pub video: Video,
    /// A small preview as a `data:` URL. Missing until it was made.
    pub picture: Option<String>,
    pub size: u64,
    /// Whether it belongs to ChompyMusic.
    pub music: bool,
}

struct Entry {
    file: String,
    size: u64,
    modified: i64,
}

impl Folder {
    pub fn locate(app: &AppHandle) -> tauri::Result<Self> {
        let videos = app.path().video_dir();
        let videos = videos.or_else(|_| app.path().home_dir().map(|home| home.join("Videos")))?;
        Ok(Self(videos.join("Chompy")))
    }

    /// The folder for videos, or the one for songs inside of it.
    pub fn create(&self, music: bool) -> std::result::Result<PathBuf, String> {
        let folder = if music {
            self.0.join(MUSIC)
        } else {
            self.0.clone()
        };
        fs::create_dir_all(&folder)
            .map_err(|error| format!("The folder could not be created: {error}"))?;
        Ok(folder)
    }

    /// The full path of a listed video. Refuses anything outside of the folder.
    pub fn path(&self, file: &str) -> Option<PathBuf> {
        let file = Path::new(file);
        let inside = file.components().all(|c| matches!(c, Component::Normal(_)));
        let path = self.0.join(file);
        (inside && is_playable(file) && path.is_file()).then_some(path)
    }

    /// The downloaded copy of a video or song, if there is one.
    pub fn downloaded(&self, video_id: &str, music: bool) -> Option<PathBuf> {
        let entries = self.scan();
        let entry = entries
            .iter()
            .find(|e| id_in(&e.file) == Some(video_id) && is_music(&e.file) == music)?;
        self.path(&entry.file)
    }

    /// Copies a file into the folder without replacing another one.
    pub fn add(&self, source: &Path, music: bool) -> io::Result<()> {
        let name = source.file_name().unwrap_or_default();
        let folder = self.create(music).map_err(io::Error::other)?;
        if source.parent() == Some(&folder) {
            return Ok(());
        }
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let extension = source.extension().unwrap_or_default().to_string_lossy();
        let mut target = folder.join(name);
        for number in 2.. {
            if !target.exists() {
                break;
            }
            target = folder.join(format!("{stem} ({number}).{extension}"));
        }
        // An unfinished copy must not look like a video.
        let partial = target.with_extension("copying");
        let copied = fs::copy(source, &partial).and_then(|_| fs::rename(&partial, &target));
        if copied.is_err() {
            let _ = fs::remove_file(&partial);
        }
        copied
    }

    fn scan(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        self.scan_folder(&self.0, MAX_DEPTH, &mut entries);
        entries.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.file.cmp(&b.file))
        });
        entries
    }

    fn scan_folder(&self, folder: &Path, depth: usize, entries: &mut Vec<Entry>) {
        let Ok(content) = fs::read_dir(folder) else {
            return;
        };
        for item in content.flatten() {
            let (path, Ok(info)) = (item.path(), item.metadata()) else {
                continue;
            };
            if info.is_dir() && depth > 1 {
                self.scan_folder(&path, depth - 1, entries);
            } else if info.is_file() && is_playable(&path) {
                // Names that are not valid text cannot be sent to the interface.
                let Some(file) = path.strip_prefix(&self.0).ok().and_then(Path::to_str) else {
                    continue;
                };
                let modified = info.modified().ok();
                let modified = modified.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
                entries.push(Entry {
                    file: file.to_owned(),
                    size: info.len(),
                    modified: modified.map_or(0, |time| time.as_secs() as i64),
                });
            }
        }
    }
}

fn is_playable(path: &Path) -> bool {
    let extension = path.extension().and_then(OsStr::to_str);
    let hidden = path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    !hidden
        && extension.is_some_and(|extension| {
            let extension = extension.to_lowercase();
            EXTENSIONS.contains(&extension.as_str()) || is_music_extension(&extension)
        })
}

fn is_music_extension(extension: &str) -> bool {
    MUSIC_EXTENSIONS.contains(&extension)
}

/// Songs are sound files, and everything in the folder for songs.
fn is_music(file: &str) -> bool {
    let path = Path::new(file);
    let extension = path.extension().and_then(OsStr::to_str);
    extension.is_some_and(|extension| is_music_extension(&extension.to_lowercase()))
        || path.components().next() == Some(Component::Normal(OsStr::new(MUSIC)))
}

/// The video ID in "Title [abc_DEF-123].mp4".
fn id_in(file: &str) -> Option<&str> {
    let stem = Path::new(file).file_stem()?.to_str()?;
    let (_, id) = stem.strip_suffix(']')?.rsplit_once('[')?;
    link::is_video_id(id).then_some(id)
}

fn title_of(file: &str) -> String {
    let stem = Path::new(file).file_stem().unwrap_or_default();
    let stem = stem.to_string_lossy();
    match id_in(file) {
        Some(id) => stem[..stem.len() - id.len() - 2].trim_end().to_owned(),
        None => stem.into_owned(),
    }
}

impl Library {
    /// Keeps what is known about a video, because its file only has the title.
    pub fn remember_download(&self, video: &Video, music: bool) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT OR REPLACE INTO downloads (video_id, music, video) VALUES (?1, ?2, ?3)",
            params![video.id, music, json!(video).to_string()],
        )?;
        Ok(())
    }

    pub fn local_videos(&self, folder: &Folder) -> Result<Vec<LocalVideo>> {
        let entries = folder.scan();
        let connection = self.0.lock().unwrap();
        let mut downloads =
            connection.prepare("SELECT video FROM downloads WHERE video_id = ?1 AND music = ?2")?;
        let mut previews = connection.prepare(
            "SELECT duration, picture FROM previews
             WHERE file = ?1 AND size = ?2 AND modified = ?3",
        )?;
        let mut videos = Vec::new();
        for Entry {
            file,
            size,
            modified,
        } in entries
        {
            let id = id_in(&file).unwrap_or_default();
            let music = is_music(&file);
            let known: Option<String> = downloads
                .query_row(params![id, music], |row| row.get(0))
                .optional()?;
            let known = known.and_then(|video| serde_json::from_str::<Video>(&video).ok());
            let preview: Option<(Option<f64>, String)> = previews
                .query_row(params![file, size as i64, modified], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .optional()?;
            let mut video = known.unwrap_or_else(|| Video {
                id: id.to_owned(),
                title: title_of(&file),
                channel: None,
                channel_id: None,
                duration: None,
                live: false,
                published: None,
                cover: None,
            });
            let (duration, picture) = preview.unzip();
            video.duration = duration.flatten().or(video.duration);
            videos.push(LocalVideo {
                file,
                video,
                picture,
                size,
                music,
            });
        }
        Ok(videos)
    }

    /// Makes missing previews. `changed` runs after each one.
    pub fn make_previews(
        &self,
        folder: &Folder,
        tools: &Tools,
        cache: &Path,
        changed: impl Fn(),
    ) -> Result<()> {
        for entry in folder.scan() {
            let known: bool = self.0.lock().unwrap().query_row(
                "SELECT EXISTS (SELECT 1 FROM previews
                 WHERE file = ?1 AND size = ?2 AND modified = ?3)",
                params![entry.file, entry.size as i64, entry.modified],
                |row| row.get(0),
            )?;
            let Some(path) = folder.path(&entry.file).filter(|_| !known) else {
                continue;
            };
            // An empty picture means that there is none, so it is not tried again.
            let (duration, picture) = preview(tools, &path, cache).unwrap_or_default();
            self.0.lock().unwrap().execute(
                "INSERT OR REPLACE INTO previews (file, size, modified, duration, picture)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    entry.file,
                    entry.size as i64,
                    entry.modified,
                    duration,
                    picture
                ],
            )?;
            changed();
        }
        Ok(())
    }
}

/// Length and one small frame of a video, read with mpv.
fn preview(tools: &Tools, video: &Path, cache: &Path) -> Option<(Option<f64>, String)> {
    let folder = cache.join("preview");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).ok()?;
    let output = tools::command(&tools.mpv)
        .args(["--no-config", "--no-audio", "--sid=no", "--start=10%"])
        .args(["--frames=1", "--vf=scale=480:-2", "--load-scripts=no"])
        .args(["--vo=image", "--vo-image-format=jpg"])
        .args(tools::ONLY_VIDEOS)
        .arg(format!("--vo-image-outdir={}", folder.display()))
        .args(["--term-playing-msg=length ${=duration}", "--"])
        .arg(video)
        .output()
        .ok()?;
    let output = String::from_utf8_lossy(&output.stdout);
    let length = output
        .lines()
        .find_map(|line| line.trim().strip_prefix("length "));
    let duration = length.and_then(|seconds| seconds.parse().ok());
    let picture = fs::read_dir(&folder).ok()?.flatten().next();
    let picture = picture.and_then(|file| fs::read(file.path()).ok());
    let _ = fs::remove_dir_all(&folder);
    let picture = picture.map(|p| format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(p)));
    Some((duration, picture.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_names() {
        assert_eq!(id_in("My video [abc_DEF-123].mp4"), Some("abc_DEF-123"));
        assert_eq!(id_in("Holiday [2026].mp4"), None);
        assert_eq!(title_of("My video [abc_DEF-123].mp4"), "My video");
        assert_eq!(title_of("trips/Holiday [2026].mp4"), "Holiday [2026]");
    }

    #[test]
    fn stays_inside_the_folder() {
        let root = std::env::temp_dir().join(format!("chompy-files-{}", std::process::id()));
        let folder = Folder(root.join("videos"));
        fs::create_dir_all(folder.0.join("trips")).unwrap();
        fs::write(root.join("secret.mp4"), "x").unwrap();
        fs::write(folder.0.join("trips/a [abc_DEF-123].MP4"), "x").unwrap();
        fs::write(folder.0.join("notes.txt"), "x").unwrap();

        assert_eq!(folder.scan().len(), 1);
        assert!(folder.downloaded("abc_DEF-123", false).is_some());
        assert!(folder.path("trips/a [abc_DEF-123].MP4").is_some());
        assert!(folder.path("../secret.mp4").is_none());
        assert!(folder
            .path(root.join("secret.mp4").to_str().unwrap())
            .is_none());
        assert!(folder.path("notes.txt").is_none());

        folder.add(&root.join("secret.mp4"), false).unwrap();
        folder.add(&root.join("secret.mp4"), false).unwrap();
        assert!(folder.path("secret (2).mp4").is_some());
        assert_eq!(folder.scan().len(), 3);

        // A song does not stand in for the video it comes from.
        assert!(folder.downloaded("abc_DEF-123", true).is_none());
        fs::write(root.join("Song [abc_DEF-124].m4a"), "x").unwrap();
        folder
            .add(&root.join("Song [abc_DEF-124].m4a"), true)
            .unwrap();
        assert!(folder.downloaded("abc_DEF-124", true).is_some());
        assert!(folder.downloaded("abc_DEF-124", false).is_none());
        assert!(is_music("trips/own.MP3") && is_music("Music/clip.webm"));
        assert!(!is_music("trips/clip.webm"));
        fs::remove_dir_all(root).unwrap();
    }
}
