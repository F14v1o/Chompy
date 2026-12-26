// Prevents an extra console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod link;
mod player;
mod tools;

use tauri::{AppHandle, Emitter, Manager, RunEvent};

use player::{Player, PlayerStatus};
use tools::ToolReport;

#[tauri::command(async)]
fn check_tools() -> ToolReport {
    tools::report()
}

#[tauri::command(async)]
fn play(app: AppHandle, link: String) -> Result<(), String> {
    let id = link::video_id(&link)?;
    player::play(&app, &id)
}

#[tauri::command(async)]
fn stop(app: AppHandle) {
    app.state::<Player>().stop();
    let _ = app.emit("player-status", PlayerStatus::Idle);
}

fn main() {
    // With NVIDIA drivers on Linux the window often stays blank otherwise:
    // https://v2.tauri.app/develop/debug/linux-graphics/
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/driver/nvidia").exists()
        && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
    {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    tauri::Builder::default()
        .manage(Player::default())
        .invoke_handler(tauri::generate_handler![check_tools, play, stop])
        .build(tauri::generate_context!())
        .expect("HaiRohr failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Player>().stop();
            }
        });
}
