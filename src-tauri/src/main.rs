// Prevents an extra console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod feed;
mod ipc;
mod library;
mod link;
mod player;
mod tools;
mod video_window;
mod videos;

use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

use library::{Channel, Library};
use player::{Control, PlayOptions, Player};
use tools::ToolReport;
use video_window::Bounds;
use videos::Video;

#[tauri::command(async)]
fn check_tools() -> ToolReport {
    tools::report()
}

/// Reads the video ID from a pasted link.
#[tauri::command]
fn video_id(link: &str) -> Result<String, &'static str> {
    link::video_id(link)
}

#[tauri::command(async)]
fn search_videos(query: &str) -> Result<Vec<Video>, String> {
    videos::search(query)
}

#[tauri::command(async)]
fn play(app: AppHandle, id: &str, options: PlayOptions) -> Result<(), String> {
    if !link::is_video_id(id) {
        return Err("This is not a valid video.".into());
    }
    player::play(&app, id, &options)
}

#[tauri::command(async)]
fn stop(player: State<Player>) {
    player.stop();
}

#[tauri::command(async)]
fn control(player: State<Player>, control: Control) -> Result<(), String> {
    player.control(&control)
}

#[tauri::command(async)]
fn set_video_bounds(player: State<Player>, bounds: Bounds) {
    player.set_bounds(bounds);
}

fn database_error(error: rusqlite::Error) -> String {
    format!("Your subscriptions could not be read or saved: {error}")
}

#[tauri::command(async)]
fn channels(library: State<Library>) -> Result<Vec<Channel>, String> {
    library.channels().map_err(database_error)
}

#[tauri::command(async)]
fn subscribe(library: State<Library>, channel: Channel) -> Result<(), String> {
    if !link::is_channel_id(&channel.id) {
        return Err("This is not a valid channel.".into());
    }
    library.subscribe(&channel).map_err(database_error)
}

#[tauri::command(async)]
fn unsubscribe(library: State<Library>, id: &str) -> Result<(), String> {
    library.unsubscribe(id).map_err(database_error)
}

#[tauri::command(async)]
fn feed(library: State<Library>) -> Result<Vec<Video>, String> {
    library.feed().map_err(database_error)
}

/// Looks for new videos. Returns the names of channels that could not be checked.
#[tauri::command(async)]
fn refresh_feed(app: AppHandle, library: State<Library>) -> Result<Vec<String>, String> {
    feed::refresh(&library, |progress| {
        let _ = app.emit("feed-progress", progress);
    })
    .map_err(database_error)
}

#[cfg(target_os = "linux")]
fn prepare_environment() {
    use std::{env, path::Path};

    // The video is embedded through X11. On Wayland that works via XWayland.
    if env::var_os("DISPLAY").is_some() {
        env::set_var("GDK_BACKEND", "x11");
    }
    // With NVIDIA drivers on Linux the window often stays blank otherwise:
    // https://v2.tauri.app/develop/debug/linux-graphics/
    if Path::new("/proc/driver/nvidia").exists()
        && env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
    {
        env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    prepare_environment();

    tauri::Builder::default()
        .manage(Player::default())
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            std::fs::create_dir_all(&folder)?;
            app.manage(Library::open(&folder.join("library.db"))?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_tools,
            video_id,
            search_videos,
            play,
            stop,
            control,
            set_video_bounds,
            channels,
            subscribe,
            unsubscribe,
            feed,
            refresh_feed
        ])
        .build(tauri::generate_context!())
        .expect("HaiRohr failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Player>().stop();
            }
        });
}
