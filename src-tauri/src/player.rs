//! Runs mpv inside the app window and reports its state to the interface.

use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex,
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    ends_with_app, ipc, programs,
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

/// Clicks and keys that land on the video instead of the interface. Messages
/// that start with "transport" have no effect while somebody else leads.
const BINDINGS: [(&str, &str); 14] = [
    ("MBTN_LEFT", "script-message transport cycle pause"),
    ("MBTN_LEFT_DBL", "script-message fullscreen"),
    ("WHEEL_UP", "add volume 5"),
    ("WHEEL_DOWN", "add volume -5"),
    ("SPACE", "script-message transport cycle pause"),
    ("k", "script-message transport cycle pause"),
    ("LEFT", "script-message transport seek -5"),
    ("RIGHT", "script-message transport seek 5"),
    ("j", "script-message transport seek -10"),
    ("l", "script-message transport seek 10"),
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
    /// A path, and the ID of the video or its path in the video folder.
    File(PathBuf, String),
    /// An address on this computer for a video from somebody else, and its key.
    Shared(String, String),
}

impl Source {
    fn address(&self) -> String {
        match self {
            Self::Online(id) => format!("ytdl://https://www.youtube.com/watch?v={id}"),
            Self::File(path, _) => path.display().to_string(),
            Self::Shared(address, _) => address.clone(),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Online(name) | Self::File(_, name) | Self::Shared(_, name) => name,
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
    /// Plays only the sound, for ChompyMusic.
    #[serde(default)]
    pub audio: bool,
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
    fn is_transport(&self) -> bool {
        matches!(
            self,
            Self::TogglePause | Self::SeekTo { .. } | Self::SeekBy { .. } | Self::Speed { .. }
        )
    }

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
    /// The name of a video that only the leader of a session may control.
    locked: Mutex<Option<String>>,
    /// Whether the quick way was refused as a possible bot. From then on it is
    /// left out, so the site gets no more requests than necessary.
    refused: AtomicBool,
}

/// Where the player is, for watching together.
#[derive(Debug)]
pub struct State {
    pub seconds: f64,
    pub paused: bool,
    pub speed: f64,
    /// Whether it has to load something before it can go on.
    pub waiting: bool,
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
    /// What is playing, see `Source::name`.
    name: String,
    loaded: bool,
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
        self.hide();
    }

    /// Hides the picture.
    fn hide(&self) {
        if let Some(window) = self.window.lock().unwrap().as_ref() {
            window.hide();
        }
    }

    /// Leaves control of a video to somebody else, or takes it back.
    pub fn lock(&self, name: Option<String>) {
        let before = std::mem::replace(&mut *self.locked.lock().unwrap(), name.clone());
        let Some(state) = before
            .filter(|_| name.is_none())
            .and_then(|name| self.state(&name))
        else {
            return;
        };
        // It may just have been catching up a little faster than normal.
        let speed = (state.speed * 4.0).round() / 4.0;
        self.send(&json!(["set_property", "speed", speed]));
    }

    fn is_locked(&self) -> bool {
        let session = self.session.lock().unwrap();
        let playing = session.running.as_ref().map(|running| &running.name);
        playing.is_some() && playing == self.locked.lock().unwrap().as_ref()
    }

    fn address(&self) -> Option<PathBuf> {
        let session = self.session.lock().unwrap();
        session.running.as_ref().map(|r| r.address.clone())
    }

    /// The state of the player, if it has loaded the video with this name.
    pub fn state(&self, name: &str) -> Option<State> {
        let address = {
            let session = self.session.lock().unwrap();
            let running = session.running.as_ref().filter(|r| r.name == name)?;
            running.address.clone()
        };
        let get = |property: &str| ipc::request(&address, &json!(["get_property", property])).ok();
        let is = |property: &str| get(property).is_some_and(|value| value == true);
        let waiting = is("paused-for-cache") || is("seeking");
        Some(State {
            paused: get("pause")?.as_bool()?,
            speed: get("speed")?.as_f64()?,
            waiting,
            seconds: get("time-pos")?.as_f64()?,
        })
    }

    /// Sends a command whose result does not matter.
    pub fn send(&self, command: &Value) {
        if let Some(address) = self.address() {
            let _ = ipc::request(&address, command);
        }
    }

    pub fn show_text(&self, text: String) {
        if let Some(address) = self.address() {
            // This must not hold anyone up while the player is busy.
            thread::spawn(move || ipc::request(&address, &json!(["show-text", text, 5000])));
        }
    }

    pub fn control(&self, control: &Control) -> Result<(), String> {
        if control.is_transport() && self.is_locked() {
            return Ok(());
        }
        let Some(address) = self.address() else {
            return Ok(());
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

    fn set_loaded(&self, id: u64) {
        let mut session = self.session.lock().unwrap();
        if session.id == id {
            if let Some(running) = &mut session.running {
                running.loaded = true;
            }
        }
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

/// Everything needed to start a video, and to start it once more.
struct Start {
    tools: Tools,
    source: Source,
    options: PlayOptions,
    window: Option<i64>,
    /// Looks up an online video without a JavaScript runtime. That saves most of
    /// the waiting time, but does not work for every video.
    quick: bool,
}

/// Skips AV1 where possible: many computers cannot decode it in hardware.
fn format_selector(max_height: u32) -> String {
    let limit = format!("[height<={max_height}]");
    format!("bv*{limit}[vcodec!^=av01]+ba/bv*{limit}+ba/b{limit}/b")
}

fn mpv_args(start: &Start, address: &Path) -> Vec<String> {
    let Start {
        tools,
        source,
        options,
        window,
        quick,
    } = start;
    let mut args = vec![
        // Ignore the user's own mpv and yt-dlp settings. They could contain
        // browser cookies that would link an account to Chompy.
        "--no-config".into(),
        "--ytdl-raw-options-append=ignore-config=".into(),
        // Otherwise Windows damages special characters in error messages.
        "--ytdl-raw-options-append=encoding=utf-8".into(),
        if *quick {
            "--ytdl-raw-options-append=no-js-runtimes=".into()
        } else {
            format!("--ytdl-raw-options-append=js-runtimes={}", tools.js_runtime)
        },
        format!(
            "--script-opts-append=ytdl_hook-ytdl_path={}",
            tools.yt_dlp.display()
        ),
        // Otherwise older versions of mpv ask yt-dlp twice before they give up.
        "--script-opts-append=ytdl_hook-try_ytdl_first=yes".into(),
        format!(
            "--ytdl-format={}",
            if options.audio {
                "ba/b".into()
            } else {
                format_selector(options.max_height)
            }
        ),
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
        // Without a sound device a song would end at once, while a video goes on.
        "--audio-fallback-to-null=yes".into(),
    ];
    args.extend(window.map(|id| format!("--wid={id}")));
    if options.audio {
        // Neither the picture nor a cover inside the file is loaded.
        args.extend(["--vid=no".into(), "--audio-display=no".into()]);
    }
    if cfg!(target_os = "linux") && window.is_some() {
        // Other outputs, such as SDL, ignore `--wid` and open their own window.
        args.push("--vo=gpu,x11".into());
    }
    if !matches!(source, Source::Online(_)) {
        args.extend(tools::ONLY_VIDEOS.map(String::from));
    }
    args.extend(["--".into(), source.address()]);
    args
}

pub fn play(app: &AppHandle, source: Source, options: PlayOptions) -> Result<(), String> {
    let player = app.state::<Player>();
    let tools = tools::locate().ok_or("A program needed for playback is missing.")?;
    let window = if options.audio {
        player.hide();
        None
    } else {
        player.window_id(app)
    };

    let refused = player.refused.load(Ordering::Relaxed);
    let quick = matches!(source, Source::Online(_)) && !refused;
    let start = Start {
        tools,
        source,
        options,
        window,
        quick,
    };
    let mut session = player.session.lock().unwrap();
    if let Some(previous) = session.running.take() {
        previous.end();
    }
    launch(app, &mut session, start)
}

fn launch(app: &AppHandle, session: &mut Session, start: Start) -> Result<(), String> {
    session.id += 1;
    let id = session.id;
    let address = ipc::address(id);

    let mut command = tools::command(&start.tools.mpv);
    if cfg!(target_os = "linux") && start.window.is_some() {
        // Embedding only works through X11, so mpv must not find Wayland.
        command
            .env("WAYLAND_DISPLAY", "chompy-disabled")
            .env("XDG_SESSION_TYPE", "x11");
    }
    command
        .args(mpv_args(&start, &address))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let name = start.source.name().to_owned();
    let handle = app.clone();
    let (sender, started) = mpsc::channel();
    // This thread stays until mpv has ended, which `ends_with_app` relies on.
    thread::spawn(move || {
        let child = ends_with_app::spawn(&mut command);
        let lines = child.map(|mut child| {
            let lines = read_lines(child.stdout.take().unwrap(), child.stderr.take().unwrap());
            (child, lines)
        });
        match lines {
            Ok((child, lines)) => {
                let _ = sender.send(Ok(child));
                watch_exit(&handle, id, start, lines);
            }
            Err(error) => drop(sender.send(Err(error))),
        }
    });
    let child = started
        .recv()
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("mpv could not start: {error}"))?;
    session.running = Some(Running {
        child,
        address: address.clone(),
        name,
        loaded: false,
    });
    // Before the session is free, so an early error cannot overtake it.
    let _ = app.emit("player-status", PlayerStatus::Loading);

    let handle = app.clone();
    thread::spawn(move || watch_events(&handle, id, &address));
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
    let mut loaded = false;
    while let Some(message) = connection.next() {
        if !player.is_current(id) {
            return;
        }
        // Files on this computer can be loaded before anyone listens. Then the
        // event is missing, but there is a position.
        let has_position = message["name"] == "time-pos" && message["data"].is_number();
        if !loaded && (message["event"] == "file-loaded" || has_position) {
            loaded = true;
            player.set_loaded(id);
            let _ = app.emit("player-status", PlayerStatus::Ready);
            let _ = app.emit("player-details", details(address));
        }
        match message["event"].as_str() {
            Some("client-message") if message["args"][0] == "transport" => {
                let command = message["args"]
                    .as_array()
                    .map_or(&[][..], |args| &args[1..]);
                if !player.is_locked() {
                    let _ = connection.send(&json!(command));
                }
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

/// Waits until mpv exits. If the quick way did not work, it starts the video
/// again the thorough way. Otherwise it reports the reason if it was an error.
fn watch_exit(app: &AppHandle, id: u64, start: Start, lines: mpsc::Receiver<String>) {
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

    let what = if start.options.audio { "song" } else { "video" };
    let mut error = error;
    if !success && start.quick && !running.loaded {
        if error.as_deref() == Some(tools::REFUSED) {
            player.refused.store(true, Ordering::Relaxed);
        }
        let again = Start {
            quick: false,
            ..start
        };
        match launch(app, &mut session, again) {
            Ok(()) => return,
            Err(message) => error = Some(message),
        }
    }
    drop(session);

    if !success {
        // A new yt-dlp is the usual cure when a video does not play.
        thread::spawn(|| programs::update(programs::AFTER_FAILURE, |_| {}));
    }
    let status = if success {
        PlayerStatus::Idle
    } else {
        let detail = error.unwrap_or_default();
        PlayerStatus::Error {
            message: format!("The {what} could not be played. {detail}")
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
    fn needs_no_javascript_for_the_quick_way() {
        let args = |quick| {
            let start = Start {
                tools: Tools {
                    mpv: "mpv".into(),
                    yt_dlp: "yt-dlp".into(),
                    js_runtime: "quickjs:qjs".into(),
                    ffmpeg: None,
                },
                source: Source::Online("aaaaaaaaaaa".into()),
                options: serde_json::from_value(json!({
                    "maxHeight": 1080, "volume": 100, "speed": 1, "start": 0,
                }))
                .unwrap(),
                window: None,
                quick,
            };
            mpv_args(&start, Path::new("socket"))
        };
        let without = "--ytdl-raw-options-append=no-js-runtimes=".to_owned();
        let with = "--ytdl-raw-options-append=js-runtimes=quickjs:qjs".to_owned();
        assert!(args(true).contains(&without) && !args(true).contains(&with));
        assert!(args(false).contains(&with) && !args(false).contains(&without));
    }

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
