// Prevents an extra console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc;
mod link;
mod player;
mod search;
mod tools;
mod video_window;

use tauri::{AppHandle, Manager, RunEvent, State};

use player::{Control, PlayOptions, Player};
use search::Video;
use tools::ToolReport;
use video_window::Bounds;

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
    search::search(query)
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
        .invoke_handler(tauri::generate_handler![
            check_tools,
            video_id,
            search_videos,
            play,
            stop,
            control,
            set_video_bounds
        ])
        .build(tauri::generate_context!())
        .expect("HaiRohr failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Player>().stop();
            }
        });
}
