//! Connects a session of watching together with the player and the interface.

use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::json;
use tauri::{async_runtime, AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, watch};

use crate::{
    files::Folder,
    player::{Player, Source, State},
    together::{self, Action, Media, Position, Profile, Room, Session, Update},
};

/// How often the leader looks at their player, and at most stays silent.
const LOOK_EVERY: Duration = Duration::from_millis(400);
const TELL_EVERY: Duration = Duration::from_millis(1200);
/// Differences in seconds. Small ones are not noticeable, medium ones are
/// corrected by playing a little faster or slower, and large ones by jumping.
const UNNOTICED: f64 = 0.06;
const JUMP: f64 = 1.2;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    state: &'static str,
    code: String,
    you: u8,
    /// Whether the session lives on this computer.
    hosting: bool,
    room: Room,
    /// Why the last session ended or could not start.
    message: Option<String>,
}

#[derive(Default)]
pub struct Company(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    view: View,
    session: Option<Session>,
    /// Counts sessions, so late news from an earlier one are ignored.
    number: u64,
    /// The own video that is shared: its key, and its path in the video folder.
    file: Option<(String, String)>,
}

impl Inner {
    fn leads(&self) -> bool {
        self.session.is_some() && self.view.you == self.view.room.leader
    }

    /// What the local player calls the shared video.
    fn playing(&self) -> Option<String> {
        let media = self.view.room.media.as_ref()?;
        if !media.id.is_empty() {
            return Some(media.id.clone());
        }
        let own = self.file.as_ref().filter(|(key, _)| *key == media.key);
        Some(own.map_or(&media.key, |(_, file)| file).clone())
    }
}

impl Company {
    pub fn view(&self) -> View {
        let view = self.0.lock().unwrap().view.clone();
        View {
            state: if view.state.is_empty() {
                "off"
            } else {
                view.state
            },
            ..view
        }
    }

    pub fn act(&self, action: Action) {
        if let Some(session) = &self.0.lock().unwrap().session {
            session.act(action);
        }
    }

    /// Shows a video to the others. `file` is an own video: its path in the
    /// video folder and in the system.
    pub fn share(&self, media: Option<Media>, file: Option<(String, PathBuf)>) {
        let mut inner = self.0.lock().unwrap();
        if !inner.leads() {
            return;
        }
        let key = together::new_key();
        let media = media.map(|media| Media {
            key: key.clone(),
            ..media
        });
        let (name, path) = file.unzip();
        inner.file = name.map(|name| (key.clone(), name));
        let session = inner.session.as_ref().unwrap();
        session.files.share(path.map(|path| (key, path)));
        session.act(Action::Share { media });
    }

    /// Where to find an own video of the session: in the video folder here, or
    /// at the computer of somebody else.
    pub fn source(&self, key: &str, folder: &Folder) -> Option<Source> {
        let inner = self.0.lock().unwrap();
        if let Some((_, file)) = inner.file.as_ref().filter(|(own, _)| own == key) {
            return Some(Source::File(folder.path(file)?, file.clone()));
        }
        let media = inner.view.room.media.as_ref()?;
        let port = inner.session.as_ref()?.port;
        let address = format!("http://127.0.0.1:{port}/{key}");
        (media.key == key).then(|| Source::Shared(address, key.into()))
    }

    pub fn is_active(&self) -> bool {
        self.0.lock().unwrap().session.is_some()
    }

    pub fn leave(&self, app: &AppHandle) {
        let mut inner = self.0.lock().unwrap();
        inner.number += 1;
        inner.session = None;
        inner.file = None;
        inner.view = View::default();
        drop(inner);
        changed(app);
    }
}

fn changed(app: &AppHandle) {
    let company = app.state::<Company>();
    let inner = company.0.lock().unwrap();
    let follows = inner.session.is_some() && !inner.leads();
    let locked = inner.playing().filter(|_| follows);
    drop(inner);
    app.state::<Player>().lock(locked);
    let _ = app.emit("together", company.view());
}

/// Starts a session, or joins one if there is a code.
pub async fn start(app: AppHandle, profile: Profile, code: Option<String>) {
    let company = app.state::<Company>();
    let hosting = code.is_none();
    let code = code.unwrap_or_else(together::new_code);
    let number = {
        let mut inner = company.0.lock().unwrap();
        inner.number += 1;
        inner.session = None;
        inner.file = None;
        inner.view = View {
            state: "connecting",
            code: code.clone(),
            hosting,
            ..View::default()
        };
        inner.number
    };
    changed(&app);

    let (sender, updates) = mpsc::unbounded_channel();
    let session = if hosting {
        Session::host(&code, profile, sender).await
    } else {
        Session::join(&code, profile, sender).await
    };
    let mut inner = company.0.lock().unwrap();
    if inner.number != number {
        return;
    }
    match session {
        Ok(session) => {
            inner.session = Some(session);
            async_runtime::spawn(listen(app.clone(), number, updates));
            async_runtime::spawn(tell(app.clone(), number));
        }
        Err(message) => {
            inner.view = View {
                message: Some(message),
                ..View::default()
            };
        }
    }
    drop(inner);
    changed(&app);
}

/// Takes in what happens in the session.
async fn listen(app: AppHandle, number: u64, mut updates: mpsc::UnboundedReceiver<Update>) {
    let company = app.state::<Company>();
    let (sender, positions) = watch::channel(None);
    async_runtime::spawn(follow(app.clone(), positions));
    while let Some(update) = updates.recv().await {
        let mut inner = company.0.lock().unwrap();
        if inner.number != number {
            return;
        }
        match update {
            Update::Room { you, room } => {
                let asked = |id: &&u8| !inner.view.room.requests.contains(id);
                let new = room.requests.iter().find(asked);
                let name = new.and_then(|id| room.members.iter().find(|m| m.id == *id));
                if let Some(member) = name.filter(|_| you == room.leader) {
                    // The page may be hidden behind a full screen video.
                    let text = format!("{} asks to lead", member.profile.name);
                    app.state::<Player>().show_text(text);
                }
                inner.view.state = "open";
                inner.view.you = you;
                inner.view.room = room;
            }
            Update::Position(position) => {
                let _ = sender.send(Some((position, Instant::now())));
                continue;
            }
            Update::Reconnecting => {
                inner.view.state = "reconnecting";
                inner.view.room = Room::default();
            }
            Update::Ended(message) => {
                inner.session = None;
                inner.file = None;
                inner.view = View {
                    message,
                    ..View::default()
                };
            }
        }
        drop(inner);
        changed(&app);
    }
}

/// As long as this computer leads, tells the others where its player is.
async fn tell(app: AppHandle, number: u64) {
    let company = app.state::<Company>();
    let mut last: Option<(Position, Instant)> = None;
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        let (key, playing) = {
            let inner = company.0.lock().unwrap();
            if inner.number != number || inner.session.is_none() {
                return;
            }
            let media = inner.view.room.media.as_ref();
            match (media, inner.playing()) {
                (Some(media), Some(playing)) if inner.leads() => (media.key.clone(), playing),
                _ => continue,
            }
        };
        let Some(state) = look(&app, playing).await else {
            continue;
        };
        let position = Position {
            key,
            seconds: state.seconds,
            // While the leader's video loads, the others wait as well.
            paused: state.paused || state.waiting,
            speed: state.speed,
        };
        let expected = last.as_ref().is_some_and(|(last, at)| {
            let passed = if last.paused {
                0.0
            } else {
                at.elapsed().as_secs_f64() * last.speed
            };
            at.elapsed() < TELL_EVERY
                && (last.key == position.key && last.paused == position.paused)
                && last.speed == position.speed
                && (last.seconds + passed - position.seconds).abs() < 0.5
        });
        if !expected {
            company.act(Action::Position(position.clone()));
            last = Some((position, Instant::now()));
        }
    }
}

async fn look(app: &AppHandle, playing: String) -> Option<State> {
    let app = app.clone();
    let task = move || app.state::<Player>().state(&playing);
    async_runtime::spawn_blocking(task).await.ok()?
}

/// Moves the player to where the leader is.
async fn follow(app: AppHandle, mut positions: watch::Receiver<Option<(Position, Instant)>>) {
    let company = app.state::<Company>();
    let mut jumped: Option<Instant> = None;
    while positions.changed().await.is_ok() {
        let Some((position, received)) = positions.borrow_and_update().clone() else {
            continue;
        };
        let (playing, live) = {
            let inner = company.0.lock().unwrap();
            let media = inner.view.room.media.as_ref();
            let media = media.filter(|media| media.key == position.key && !inner.leads());
            match (media, inner.playing()) {
                (Some(media), Some(playing)) => (playing, media.live),
                _ => continue,
            }
        };
        let app = app.clone();
        let recently = jumped.is_some_and(|at| at.elapsed() < Duration::from_secs(12));
        let task = move || {
            let player = app.state::<Player>();
            let state = player.state(&playing)?;
            // Until it has data again, the position says nothing.
            if state.waiting {
                return None;
            }
            let passed = if position.paused {
                0.0
            } else {
                received.elapsed().as_secs_f64() * position.speed
            };
            let mut target = position.clone();
            // Comes from another computer, so it is kept to what this app offers.
            target.speed = target.speed.clamp(0.25, 4.0);
            target.seconds += passed;
            let correction = correct(&target, &state, live, recently);
            if let Some(seconds) = correction.jump {
                player.send(&json!(["seek", seconds, "absolute+exact"]));
            }
            if state.paused != target.paused {
                player.send(&json!(["set_property", "pause", target.paused]));
            }
            if (state.speed - correction.speed).abs() > 0.001 {
                player.send(&json!(["set_property", "speed", correction.speed]));
            }
            correction.jump
        };
        if let Ok(Some(_)) = async_runtime::spawn_blocking(task).await {
            jumped = Some(Instant::now());
        }
    }
}

#[derive(Debug, PartialEq)]
struct Correction {
    jump: Option<f64>,
    speed: f64,
}

/// `recently` tells whether there was a jump just before. If that was not enough,
/// loading took too long, so the next one goes further ahead.
fn correct(target: &Position, mine: &State, live: bool, recently: bool) -> Correction {
    let behind = target.seconds - mine.seconds;
    let speed = target.speed;
    // Live streams start at different points for everyone.
    if live {
        return Correction { jump: None, speed };
    }
    if target.paused {
        let jump = (behind.abs() > 0.1).then_some(target.seconds.max(0.0));
        return Correction { jump, speed };
    }
    if behind.abs() > JUMP {
        let ahead = if recently {
            behind.clamp(0.0, 6.0)
        } else {
            0.0
        };
        let jump = Some((target.seconds + ahead).max(0.0));
        return Correction { jump, speed };
    }
    let adjust = if behind.abs() > UNNOTICED {
        (behind * 0.4).clamp(-0.1, 0.1)
    } else {
        0.0
    };
    Correction {
        jump: None,
        speed: speed * (1.0 + adjust),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn correction(target: f64, mine: f64, paused: bool, recently: bool) -> Correction {
        let target = Position {
            key: String::new(),
            seconds: target,
            paused,
            speed: 1.0,
        };
        let mine = State {
            seconds: mine,
            paused,
            speed: 1.0,
            waiting: false,
        };
        correct(&target, &mine, false, recently)
    }

    #[test]
    fn corrects_differences() {
        let speed = |speed| Correction { jump: None, speed };
        let jump = |to| Correction {
            jump: Some(to),
            speed: 1.0,
        };
        assert_eq!(correction(10.0, 10.04, false, false), speed(1.0));
        assert_eq!(correction(10.5, 10.0, false, false), speed(1.1));
        assert_eq!(correction(10.0, 11.0, false, false), speed(0.9));
        assert_eq!(correction(20.0, 10.0, false, false), jump(20.0));
        assert_eq!(correction(20.0, 17.0, false, true), jump(23.0));
        assert_eq!(correction(10.0, 11.0, true, false), jump(10.0));
        assert_eq!(correction(10.0, 10.05, true, false), speed(1.0));
    }
}
