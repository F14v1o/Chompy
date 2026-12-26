//! Startet mpv in einem eigenen Fenster und meldet den Zustand an die Oberfläche.

use std::{
    io::{BufRead, BufReader, Read},
    process::{Child, Stdio},
    sync::{mpsc, Mutex},
    thread,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::tools::{self, Tools};

const PLAYING: &str = "HAIROHR_PLAYING";
const MAX_HEIGHT: u32 = 1080;

#[derive(Clone, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum PlayerStatus {
    Idle,
    Loading,
    Playing { title: String, height: Option<u32> },
    Error { message: String },
}

#[derive(Default)]
pub struct Player(Mutex<Session>);

#[derive(Default)]
struct Session {
    /// Zählt jeden Start. Meldungen eines schon ersetzten Players werden so ignoriert.
    id: u64,
    child: Option<Child>,
}

impl Player {
    pub fn stop(&self) {
        let mut session = self.0.lock().unwrap();
        session.id += 1;
        if let Some(mut child) = session.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn mpv_args(tools: &Tools, video_id: &str) -> Vec<String> {
    vec![
        // Eigene mpv- und yt-dlp-Einstellungen bleiben aussen vor. Dort könnten
        // Browser-Cookies eingetragen sein, die ein Konto mit HaiRohr verknüpfen.
        "--no-config".into(),
        "--ytdl-raw-options-append=ignore-config=".into(),
        format!("--ytdl-raw-options-append=js-runtimes={}", tools.js_runtime),
        format!("--script-opts-append=ytdl_hook-ytdl_path={}", tools.yt_dlp.display()),
        format!("--ytdl-format=bestvideo[height<={MAX_HEIGHT}]+bestaudio/best[height<={MAX_HEIGHT}]/best"),
        "--hwdec=auto-safe".into(),
        "--autofit-larger=85%x85%".into(),
        "--title=${media-title}".into(),
        "--input-terminal=no".into(),
        "--term-status-msg=".into(),
        "--msg-level=all=info".into(),
        format!("--term-playing-msg={PLAYING} ${{current-tracks/video/demux-h}} ${{media-title}}"),
        "--".into(),
        format!("ytdl://https://www.youtube.com/watch?v={video_id}"),
    ]
}

fn parse_playing(line: &str) -> Option<PlayerStatus> {
    let rest = line.trim().strip_prefix(PLAYING)?.trim_start();
    let (height, title) = rest.split_once(' ').unwrap_or((rest, ""));
    Some(PlayerStatus::Playing {
        title: title.to_owned(),
        height: height.parse().ok(),
    })
}

/// Kürzt "[ytdl_hook] ERROR: [youtube] abc: Video unavailable" auf den lesbaren Teil.
fn parse_error(line: &str) -> Option<String> {
    let (_, message) = line.split_once("ERROR: ")?;
    let message = match message
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(": "))
    {
        Some((_, text)) => text,
        None => message,
    };
    Some(message.trim().to_owned())
}

pub fn play(app: &AppHandle, video_id: &str) -> Result<(), String> {
    let player = app.state::<Player>();
    player.stop();

    let tools = tools::locate().ok_or("Es fehlt noch ein Programm zum Abspielen.")?;
    let mut child = tools::command(&tools.mpv)
        .args(mpv_args(&tools, video_id))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("mpv startet nicht: {error}"))?;

    let lines = read_lines(child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let id = {
        let mut session = player.0.lock().unwrap();
        // Zwei schnelle Klicks: Der spätere Start ersetzt den früheren.
        if let Some(mut previous) = session.child.replace(child) {
            let _ = previous.kill();
            let _ = previous.wait();
        }
        session.id += 1;
        session.id
    };
    let _ = app.emit("player-status", PlayerStatus::Loading);

    let app = app.clone();
    thread::spawn(move || watch(&app, id, lines));
    Ok(())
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

/// Läuft, bis mpv sich beendet, und meldet Start, Fehler und Ende.
fn watch(app: &AppHandle, id: u64, lines: mpsc::Receiver<String>) {
    let player = app.state::<Player>();
    let mut started = false;
    let mut last_error = None;

    for line in lines {
        if let Some(status) = parse_playing(&line) {
            started = true;
            if player.0.lock().unwrap().id == id {
                let _ = app.emit("player-status", status);
            }
        } else if let Some(message) = parse_error(&line) {
            last_error = Some(message);
        }
    }

    let mut session = player.0.lock().unwrap();
    if session.id != id {
        return;
    }
    let success = session
        .child
        .take()
        .and_then(|mut child| child.wait().ok())
        .is_some_and(|status| status.success());
    drop(session);

    let status = if success {
        PlayerStatus::Idle
    } else {
        let fallback = if started {
            "Die Wiedergabe wurde unerwartet beendet."
        } else {
            "Das Video liess sich nicht laden."
        };
        PlayerStatus::Error {
            message: last_error.map_or(fallback.into(), |detail| format!("{fallback} {detail}")),
        }
    };
    let _ = app.emit("player-status", status);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_playing_line() {
        match parse_playing("HAIROHR_PLAYING 1080 Ein Titel: Teil 2\n") {
            Some(PlayerStatus::Playing { title, height }) => {
                assert_eq!(title, "Ein Titel: Teil 2");
                assert_eq!(height, Some(1080));
            }
            _ => panic!("nicht erkannt"),
        }
    }

    #[test]
    fn shortens_errors() {
        let line = "[ytdl_hook] ERROR: [youtube] abc_DEF-123: Video unavailable\n";
        assert_eq!(parse_error(line).as_deref(), Some("Video unavailable"));
        assert_eq!(
            parse_error("ERROR: Kein Netz").as_deref(),
            Some("Kein Netz")
        );
        assert_eq!(parse_error("alles gut"), None);
    }
}
