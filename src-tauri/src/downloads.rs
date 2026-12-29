//! Downloads videos with yt-dlp, one after the other.

use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    files::Folder,
    library::Library,
    tools::{self, Tools},
    videos::Video,
};

/// How yt-dlp reports its progress: finished and expected bytes.
const PROGRESS: &str = "download:progress %(progress.downloaded_bytes)s \
    %(progress.total_bytes,progress.total_bytes_estimate)s";

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum State {
    Waiting,
    Running { percent: f64 },
    Failed { message: String },
}

struct Job {
    video: Video,
    /// Only the sound, for ChompyMusic.
    music: bool,
    max_height: u32,
    state: State,
}

#[derive(Default)]
pub struct Downloads(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// Everything that is not finished, by the order it was asked for.
    jobs: BTreeMap<u64, Job>,
    last: u64,
    working: bool,
    running: Option<(u64, Child)>,
}

/// What the interface shows about a download.
#[derive(Serialize)]
pub struct Download {
    video: Video,
    music: bool,
    #[serde(flatten)]
    state: State,
}

impl Downloads {
    pub fn list(&self) -> Vec<Download> {
        let inner = self.0.lock().unwrap();
        let downloads = inner.jobs.values().map(|job| Download {
            video: job.video.clone(),
            music: job.music,
            state: job.state.clone(),
        });
        downloads.collect()
    }

    fn cancel(&self, video_id: &str, music: bool) {
        let mut inner = self.0.lock().unwrap();
        inner
            .jobs
            .retain(|_, job| job.video.id != video_id || job.music != music);
        let abandoned = inner
            .running
            .as_ref()
            .is_some_and(|(key, _)| !inner.jobs.contains_key(key));
        if abandoned {
            end(&mut inner.running.as_mut().unwrap().1);
        }
    }

    pub fn cancel_all(&self) {
        let mut inner = self.0.lock().unwrap();
        inner.jobs.clear();
        if let Some((_, child)) = &mut inner.running {
            end(child);
        }
    }

    /// Returns whether the job is still wanted.
    fn set_state(&self, key: u64, state: State) -> bool {
        let mut inner = self.0.lock().unwrap();
        let job = inner.jobs.get_mut(&key);
        job.map(|job| job.state = state).is_some()
    }
}

/// yt-dlp starts a process of its own, so both have to end.
fn end(child: &mut Child) {
    #[cfg(unix)]
    // SAFETY: Only sends a signal. The group was created for this child alone,
    // and its number stays reserved until the child has been waited for.
    unsafe {
        libc::killpg(child.id() as libc::pid_t, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let mut taskkill = tools::command(Path::new("taskkill"));
        let id = child.id().to_string();
        let _ = taskkill.args(["/F", "/T", "/PID", &id]).output();
    }
    let _ = child.kill();
}

/// Stops a download or removes a failed one from the list.
pub fn cancel(app: &AppHandle, video_id: &str, music: bool) {
    app.state::<Downloads>().cancel(video_id, music);
    if let Ok(folder) = unfinished_folder(app, music) {
        remove_unfinished(&folder, video_id);
    }
    changed(app);
}

fn unfinished_folder(app: &AppHandle, music: bool) -> Result<PathBuf, String> {
    let cache = app.path().app_cache_dir();
    let name = if music { "songs" } else { "downloads" };
    Ok(cache.map_err(|error| error.to_string())?.join(name))
}

fn changed(app: &AppHandle) {
    let _ = app.emit("downloads-changed", ());
}

pub fn start(app: &AppHandle, video: Video, music: bool, max_height: u32) {
    let downloads = app.state::<Downloads>();
    let mut inner = downloads.0.lock().unwrap();
    let id = &video.id;
    // Starting a failed one again replaces it.
    let same = |job: &Job| &job.video.id == id && job.music == music;
    inner
        .jobs
        .retain(|_, job| !same(job) || !matches!(job.state, State::Failed { .. }));
    if inner.jobs.values().any(same) {
        return;
    }
    inner.last += 1;
    let key = inner.last;
    let state = State::Waiting;
    inner.jobs.insert(
        key,
        Job {
            video,
            music,
            max_height,
            state,
        },
    );
    if !inner.working {
        inner.working = true;
        let app = app.clone();
        thread::spawn(move || work(&app));
    }
    drop(inner);
    changed(app);
}

fn work(app: &AppHandle) {
    let downloads = app.state::<Downloads>();
    loop {
        let mut inner = downloads.0.lock().unwrap();
        let next = inner
            .jobs
            .iter()
            .find(|(_, job)| job.state == State::Waiting);
        let Some((&key, job)) = next else {
            inner.working = false;
            return;
        };
        let (video, music, max_height) = (job.video.clone(), job.music, job.max_height);
        drop(inner);

        match run(app, key, &video, music, max_height) {
            Ok(()) => drop(downloads.0.lock().unwrap().jobs.remove(&key)),
            Err(message) => drop(downloads.set_state(key, State::Failed { message })),
        }
        changed(app);
    }
}

fn run(
    app: &AppHandle,
    key: u64,
    video: &Video,
    music: bool,
    max_height: u32,
) -> Result<(), String> {
    let downloads = app.state::<Downloads>();
    let tools = tools::locate().ok_or("A program needed for downloading is missing.")?;
    let folder = app.state::<Folder>();
    let unfinished = unfinished_folder(app, music)?;
    fs::create_dir_all(&unfinished).map_err(|error| error.to_string())?;
    if !downloads.set_state(key, State::Running { percent: 0.0 }) {
        return Ok(());
    }
    changed(app);

    let mut command = command(
        &tools,
        video,
        music,
        max_height,
        &folder.create(music)?,
        &unfinished,
    );
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("yt-dlp could not start: {error}"))?;
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let errors = thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    {
        let mut inner = downloads.0.lock().unwrap();
        // It may have been cancelled while the program started.
        if !inner.jobs.contains_key(&key) {
            end(&mut child);
        }
        inner.running = Some((key, child));
    }

    let mut shown = 0.0;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        // Picture and sound arrive one after the other. The bar never goes back.
        let Some(percent) = percent(&line).filter(|percent| *percent >= shown + 1.0) else {
            continue;
        };
        shown = percent;
        downloads.set_state(key, State::Running { percent });
        changed(app);
    }

    let errors = errors.join().unwrap_or_default();
    let mut inner = downloads.0.lock().unwrap();
    let status = inner
        .running
        .take()
        .and_then(|(_, mut child)| child.wait().ok());
    let cancelled = !inner.jobs.contains_key(&key);
    drop(inner);
    if cancelled {
        remove_unfinished(&unfinished, &video.id);
        return Ok(());
    }
    if folder.downloaded(&video.id, music).is_none() {
        let reason = errors.lines().rev().find_map(tools::readable_error);
        return Err(match (reason, status.is_some_and(|s| s.success())) {
            (Some(reason), _) => reason,
            (None, true) => "Live streams cannot be downloaded.".into(),
            (None, false) => "The download failed.".into(),
        });
    }
    let library = app.state::<Library>();
    library
        .remember_download(video, music)
        .map_err(|error| error.to_string())
}

fn command(
    tools: &Tools,
    video: &Video,
    music: bool,
    max_height: u32,
    folder: &Path,
    unfinished: &Path,
) -> Command {
    let mut command = tools.yt_dlp_command();
    // Without ffmpeg, picture and sound cannot be joined. Some videos also
    // exist in one piece, but only in low quality.
    match &tools.ffmpeg {
        // Sound comes in one piece. MPEG-4 plays almost everywhere.
        ffmpeg if music => {
            command.args(["--format", "ba[ext=m4a]/ba/b"]);
            match ffmpeg {
                Some(ffmpeg) => command
                    .args(["--embed-metadata", "--ffmpeg-location"])
                    .arg(ffmpeg),
                None => command.args(["--fixup", "never"]),
            }
        }
        Some(ffmpeg) => command
            .args(["--format", "bv*+ba/b", "--merge-output-format", "mp4/mkv"])
            .arg("--ffmpeg-location")
            .arg(ffmpeg),
        None => command.args(["--format", "b", "--fixup", "never"]),
    };
    // H.264 and AAC play almost everywhere, which matters for files.
    if !music {
        let order = format!("res:{max_height},vcodec:h264,acodec:aac");
        command.args(["--format-sort", &order]);
    }
    command
        .args(["--match-filters", "!is_live"])
        .args(["--no-playlist", "--no-mtime", "--windows-filenames"])
        .args(["--output", "%(title).120B [%(id)s].%(ext)s"])
        .args(["--encoding", "utf-8", "--newline", "--progress"])
        .args(["--progress-template", PROGRESS])
        .arg("--paths")
        .arg(folder)
        .arg("--paths")
        .arg(format!("temp:{}", unfinished.display()))
        .arg("--")
        .arg(format!("https://www.youtube.com/watch?v={}", video.id));
    command
}

fn percent(line: &str) -> Option<f64> {
    let (done, total) = line.trim().strip_prefix("progress ")?.split_once(' ')?;
    let (done, total) = (done.parse::<f64>().ok()?, total.parse::<f64>().ok()?);
    (total > 0.0).then(|| (done / total * 100.0).clamp(0.0, 100.0).floor())
}

fn remove_unfinished(folder: &Path, video_id: &str) {
    let marker = format!("[{video_id}]");
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        if file.file_name().to_string_lossy().contains(&marker) {
            let _ = fs::remove_file(file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress() {
        assert_eq!(percent("progress 50 200"), Some(25.0));
        assert_eq!(percent("progress 50 200.5\r"), Some(24.0));
        assert_eq!(percent("progress 50 NA"), None);
        assert_eq!(percent("something else"), None);
    }
}
