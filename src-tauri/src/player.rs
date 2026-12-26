//! Runs mpv inside the app window and reports its state to the interface.

use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{mpsc, Mutex},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    ipc,
    tools::{self, Tools},
    video_window::{Bounds, VideoWindow},
};

/// Properties the interface is kept up to date about.
const OBSERVED: [&str; 12] = [
    "time-pos",
    "duration",
    "demuxer-cache-time",
    "pause",
    "paused-for-cache",
    "eof-reached",
    "volume",
    "mute",
    "speed",
    "height",
    "sid",
    "track-list",
];

/// Clicks and keys that land on the video instead of the interface.
const BINDINGS: [(&str, &str); 14] = [
    ("MBTN_LEFT", "cycle pause"),
    ("MBTN_LEFT_DBL", "script-message fullscreen"),
    ("WHEEL_UP", "add volume 5"),
    ("WHEEL_DOWN", "add volume -5"),
    ("SPACE", "cycle pause"),
    ("k", "cycle pause"),
    ("LEFT", "seek -5"),
    ("RIGHT", "seek 5"),
    ("j", "seek -10"),
    ("l", "seek 10"),
    ("UP", "add volume 5"),
    ("DOWN", "add volume -5"),
    ("m", "cycle mute"),
    ("f", "script-message fullscreen"),
];

#[derive(Clone, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum PlayerStatus {
    Idle,
    Loading,
    Ready,
    Error { message: String },
}

pub enum Source {
    /// A video ID.
    Online(String),
    File(PathBuf),
}

impl Source {
    fn address(&self) -> String {
        match self {
            Self::Online(id) => format!("ytdl://https://www.youtube.com/watch?v={id}"),
            Self::File(path) => path.display().to_string(),
        }
    }
}

/// What the interface asks for when it starts a video.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayOptions {
    max_height: u32,
    volume: f64,
    speed: f64,
    /// Position in seconds, used when the quality changes mid-video.
    start: f64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Control {
    TogglePause,
    ToggleMute,
    SeekTo {
        seconds: f64,
    },
    SeekBy {
        seconds: f64,
    },
    Volume {
        value: f64,
    },
    Speed {
        value: f64,
    },
    /// `None` turns subtitles off.
    Subtitles {
        track: Option<i64>,
    },
}

impl Control {
    fn command(&self) -> Value {
        match self {
            Self::TogglePause => json!(["cycle", "pause"]),
            Self::ToggleMute => json!(["cycle", "mute"]),
            Self::SeekTo { seconds } => json!(["seek", seconds, "absolute"]),
            Self::SeekBy { seconds } => json!(["seek", seconds, "relative"]),
            Self::Volume { value } => json!(["set_property", "volume", value.clamp(0.0, 100.0)]),
            Self::Speed { value } => json!(["set_property", "speed", value.clamp(0.25, 4.0)]),
            Self::Subtitles { track: Some(id) } => json!(["set_property", "sid", id]),
            Self::Subtitles { track: None } => json!(["set_property", "sid", "no"]),
        }
    }
}

#[derive(Default)]
pub struct Player {
    session: Mutex<Session>,
    window: Mutex<Option<VideoWindow>>,
    bounds: Mutex<Bounds>,
}

#[derive(Default)]
struct Session {
    /// Counts every start, so messages from a replaced player are ignored.
    id: u64,
    running: Option<Running>,
}

struct Running {
    child: Child,
    address: PathBuf,
}

impl Running {
    fn end(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        ipc::clean_up(&self.address);
    }
}

impl Player {
    pub fn stop(&self) {
        let mut session = self.session.lock().unwrap();
        session.id += 1;
        if let Some(running) = session.running.take() {
            running.end();
        }
        drop(session);
        if let Some(window) = self.window.lock().unwrap().as_ref() {
            window.hide();
        }
    }

    pub fn control(&self, control: &Control) -> Result<(), String> {
        let address = match &self.session.lock().unwrap().running {
            Some(running) => running.address.clone(),
            None => return Ok(()),
        };
        ipc::request(&address, &control.command()).map(drop)
    }

    pub fn set_bounds(&self, bounds: Bounds) {
        *self.bounds.lock().unwrap() = bounds;
        if let Some(window) = self.window.lock().unwrap().as_ref() {
            window.set_bounds(bounds);
        }
    }

    fn is_current(&self, id: u64) -> bool {
        self.session.lock().unwrap().id == id
    }

    /// Prepares the video area and returns its id. Without X11 there is none,
    /// and mpv falls back to a window of its own.
    fn window_id(&self, app: &AppHandle) -> Option<i64> {
        let mut window = self.window.lock().unwrap();
        if window.is_none() {
            match VideoWindow::create(app) {
                Ok(created) => *window = Some(created),
                Err(error) => eprintln!("Video opens in its own window: {error}"),
            }
        }
        let window = window.as_ref()?;
        window.set_bounds(*self.bounds.lock().unwrap());
        Some(window.id())
    }
}

/// Skips AV1 where possible: many computers cannot decode it in hardware.
fn format_selector(max_height: u32) -> String {
    let limit = format!("[height<={max_height}]");
    format!("bv*{limit}[vcodec!^=av01]+ba/bv*{limit}+ba/b{limit}/b")
}

fn mpv_args(
    tools: &Tools,
    source: &Source,
    options: &PlayOptions,
    window: Option<i64>,
    address: &Path,
) -> Vec<String> {
    let mut args = vec![
        // Ignore the user's own mpv and yt-dlp settings. They could contain
        // browser cookies that would link an account to Chompy.
        "--no-config".into(),
        "--ytdl-raw-options-append=ignore-config=".into(),
        format!("--ytdl-raw-options-append=js-runtimes={}", tools.js_runtime),
        format!(
            "--script-opts-append=ytdl_hook-ytdl_path={}",
            tools.yt_dlp.display()
        ),
        format!("--ytdl-format={}", format_selector(options.max_height)),
        format!("--input-ipc-server={}", address.display()),
        format!("--volume={}", options.volume.clamp(0.0, 100.0)),
        format!("--speed={}", options.speed.clamp(0.25, 4.0)),
        format!("--start={}", options.start.max(0.0)),
        "--volume-max=100".into(),
        "--hwdec=auto-safe".into(),
        "--keep-open=yes".into(),
        "--sid=no".into(),
        "--osc=no".into(),
        "--osd-level=0".into(),
        "--input-default-bindings=no".into(),
        "--input-terminal=no".into(),
        "--term-status-msg=".into(),
        "--msg-level=all=error".into(),
        "--title=Chompy".into(),
        "--audio-client-name=Chompy".into(),
    ];
    args.extend(window.map(|id| format!("--wid={id}")));
    if cfg!(target_os = "linux") && window.is_some() {
        // Other outputs, such as SDL, ignore `--wid` and open their own window.
        args.push("--vo=gpu-next,gpu,x11".into());
    }
    args.extend(["--".into(), source.address()]);
    args
}

pub fn play(app: &AppHandle, source: &Source, options: &PlayOptions) -> Result<(), String> {
    let player = app.state::<Player>();
    let tools = tools::locate().ok_or("A program needed for playback is missing.")?;
    let window = player.window_id(app);

    let mut session = player.session.lock().unwrap();
    if let Some(previous) = session.running.take() {
        previous.end();
    }
    session.id += 1;
    let id = session.id;
    let address = ipc::address(id);

    let mut command = tools::command(&tools.mpv);
    if cfg!(target_os = "linux") && window.is_some() {
        // Embedding only works through X11, so mpv must not find Wayland.
        command
            .env("WAYLAND_DISPLAY", "chompy-disabled")
            .env("XDG_SESSION_TYPE", "x11");
    }
    let mut child = command
        .args(mpv_args(&tools, source, options, window, &address))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("mpv could not start: {error}"))?;
    let lines = read_lines(child.stdout.take().unwrap(), child.stderr.take().unwrap());
    session.running = Some(Running {
        child,
        address: address.clone(),
    });
    drop(session);

    let _ = app.emit("player-status", PlayerStatus::Loading);
    let handle = app.clone();
    thread::spawn(move || watch_events(&handle, id, &address));
    let handle = app.clone();
    thread::spawn(move || watch_exit(&handle, id, lines));
    Ok(())
}

/// Forwards mpv's properties and clicks to the interface until mpv exits.
fn watch_events(app: &AppHandle, id: u64, address: &Path) {
    let player = app.state::<Player>();
    let Ok(mut connection) = ipc::Connection::open(address, Duration::from_secs(10)) else {
        return;
    };
    for (key, command) in BINDINGS.iter().chain(&[("ESC", "script-message escape")]) {
        let _ = connection.send(&json!(["keybind", key, command]));
    }
    for property in OBSERVED.iter().chain(&["mouse-pos"]) {
        let _ = connection.send(&json!(["observe_property", 1, property]));
    }

    let mut last_tick = None;
    while let Some(message) = connection.next() {
        if !player.is_current(id) {
            return;
        }
        match message["event"].as_str() {
            Some("file-loaded") => {
                let _ = app.emit("player-status", PlayerStatus::Ready);
                let _ = app.emit("player-details", details(address));
            }
            Some("client-message") => {
                let _ = app.emit("player-message", &message["args"][0]);
            }
            Some("property-change") if message["name"] == "mouse-pos" => {
                let _ = app.emit("player-message", "mouse");
            }
            Some("property-change") => {
                // The position changes with every frame. Four updates a second are enough.
                if message["name"] == "time-pos" {
                    let tick = message["data"]
                        .as_f64()
                        .map(|seconds| (seconds * 4.0) as i64);
                    if tick == last_tick {
                        continue;
                    }
                    last_tick = tick;
                }
                let property = json!({ "name": message["name"], "value": message["data"] });
                let _ = app.emit("player-property", property);
            }
            _ => {}
        }
    }
}

/// Title, channel and date of the current video. Older mpv versions only know the title.
fn details(address: &Path) -> Value {
    let get = |property: &str| ipc::request(address, &json!(["get_property", property])).ok();
    let info: Value = get("user-data/mpv/ytdl/json-subprocess-result")
        .and_then(|result| serde_json::from_str(result["stdout"].as_str()?).ok())
        .unwrap_or_default();
    let channel = if info["channel"].is_string() {
        &info["channel"]
    } else {
        &info["uploader"]
    };
    json!({
        "title": get("media-title"),
        "channel": channel,
        "channelId": info["channel_id"],
        "published": info["timestamp"],
    })
}

fn read_lines(
    stdout: impl Read + Send + 'static,
    stderr: impl Read + Send + 'static,
) -> mpsc::Receiver<String> {
    fn forward(source: impl Read + Send + 'static, sender: mpsc::Sender<String>) {
        thread::spawn(move || {
            let mut reader = BufReader::new(source);
            let mut buffer = Vec::new();
            while matches!(reader.read_until(b'\n', &mut buffer), Ok(count) if count > 0) {
                if sender
                    .send(String::from_utf8_lossy(&buffer).into_owned())
                    .is_err()
                {
                    break;
                }
                buffer.clear();
            }
        });
    }
    let (sender, receiver) = mpsc::channel();
    forward(stdout, sender.clone());
    forward(stderr, sender);
    receiver
}

/// Waits until mpv exits and reports the reason if it was an error.
fn watch_exit(app: &AppHandle, id: u64, lines: mpsc::Receiver<String>) {
    let player = app.state::<Player>();
    let error = lines
        .iter()
        .filter_map(|line| tools::readable_error(&line))
        .last();

    let mut session = player.session.lock().unwrap();
    if session.id != id {
        return;
    }
    let Some(mut running) = session.running.take() else {
        return;
    };
    let success = running.child.wait().is_ok_and(|status| status.success());
    ipc::clean_up(&running.address);
    drop(session);

    let status = if success {
        PlayerStatus::Idle
    } else {
        let detail = error.unwrap_or_default();
        PlayerStatus::Error {
            message: format!("The video could not be played. {detail}")
                .trim_end()
                .to_owned(),
        }
    };
    let _ = app.emit("player-status", status);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_controls_from_the_interface() {
        let parse = |value| serde_json::from_value::<Control>(value).unwrap().command();
        assert_eq!(
            parse(json!({ "type": "togglePause" })),
            json!(["cycle", "pause"])
        );
        assert_eq!(
            parse(json!({ "type": "volume", "value": 250 })),
            json!(["set_property", "volume", 100.0])
        );
        assert_eq!(
            parse(json!({ "type": "subtitles", "track": null })),
            json!(["set_property", "sid", "no"])
        );
    }
}
