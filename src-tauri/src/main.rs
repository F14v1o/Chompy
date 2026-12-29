// Prevents an extra console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod comments;
mod company;
mod details;
mod downloads;
mod ends_with_app;
mod feed;
mod files;
mod import;
mod ipc;
mod library;
mod link;
mod music;
mod overlay;
mod player;
mod playlists;
mod programs;
mod recommend;
mod together;
mod tools;
mod updates;
mod video_window;
mod videos;

use std::path::Path;

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use comments::Page;
use company::{Company, View};
use downloads::{Download, Downloads};
use files::{Folder, LocalVideo};
use import::Summary;
use library::{Channel, Library};
use player::{Control, PlayOptions, Player, Source};
use playlists::Playlist;
use together::{Action, Media, Profile};
use tools::ToolReport;
use updates::NewVersion;
use video_window::Bounds;
use videos::Video;

#[tauri::command(async)]
fn check_tools() -> ToolReport {
    tools::report()
}

/// Fetches yt-dlp, or a newer version of it. Returns whether anything changed.
#[tauri::command(async)]
fn prepare_programs(app: AppHandle) -> Result<bool, String> {
    let shown = std::cell::Cell::new(u64::MAX);
    programs::update(programs::REGULARLY, |percent| {
        if shown.replace(percent) != percent {
            let _ = app.emit("program-progress", percent);
        }
    })
}

#[tauri::command]
fn can_update(app: AppHandle) -> bool {
    updates::is_supported(&app)
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<NewVersion>, String> {
    updates::check(&app).await
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    updates::install(&app).await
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

/// The first comments of a video, or the part that a token stands for.
#[tauri::command(async)]
fn comments(id: &str, token: Option<String>) -> Result<Page, String> {
    match token {
        Some(token) => comments::more(&token),
        None if link::is_video_id(id) => comments::first(id),
        None => Err("This is not a valid video.".into()),
    }
}

/// Plays a file from the video folder, an own video of somebody else in the
/// session, or a video by its ID. Returns whether it exists in one quality only.
#[tauri::command(async)]
fn play(
    app: AppHandle,
    folder: State<Folder>,
    company: State<Company>,
    id: &str,
    file: Option<String>,
    shared: Option<String>,
    options: PlayOptions,
) -> Result<bool, String> {
    let music = options.audio;
    let source = match (file, shared) {
        (Some(file), _) => {
            let path = folder.path(&file).ok_or("This file no longer exists.")?;
            // Downloads count as the video they are a copy of.
            let name = if id.is_empty() { file } else { id.into() };
            Source::File(path, name)
        }
        (None, Some(key)) if id.is_empty() => {
            let source = company.source(&key, &folder);
            source.ok_or("This video is no longer shared.")?
        }
        _ if !link::is_video_id(id) => return Err("This is not a valid video.".into()),
        // The sound of a downloaded video is as good as a song.
        _ => match folder
            .downloaded(id, music)
            .or_else(|| folder.downloaded(id, false))
        {
            Some(path) => Source::File(path, id.into()),
            None => Source::Online(id.into()),
        },
    };
    let stored = !matches!(source, Source::Online(_));
    player::play(&app, source, options)?;
    Ok(stored)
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
    format!("Your library could not be read or saved: {error}")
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

/// Known videos of one or all subscriptions, without going online.
#[tauri::command(async)]
fn feed(library: State<Library>, channel: Option<&str>) -> Result<Vec<Video>, String> {
    library.feed(channel).map_err(database_error)
}

/// Looks for new videos. Returns the names of channels that could not be checked.
#[tauri::command(async)]
fn refresh_feed(app: AppHandle, library: State<Library>) -> Result<Vec<String>, String> {
    feed::refresh(&library, |progress| {
        let _ = app.emit("feed-progress", progress);
    })
    .map_err(database_error)
}

/// The current videos of a channel, subscribed or not.
#[tauri::command(async)]
fn channel_videos(library: State<Library>, id: &str) -> Result<Vec<Video>, String> {
    if !link::is_channel_id(id) {
        return Err("This is not a valid channel.".into());
    }
    let tools = tools::locate().ok_or("A program needed for loading videos is missing.")?;
    let videos = videos::of_channel(&tools, id, 60).map_err(|detail| {
        let detail = detail.unwrap_or_default();
        format!("The channel could not be loaded. {detail}")
            .trim_end()
            .to_owned()
    })?;
    library.store(id, &videos, false).map_err(database_error)?;
    Ok(videos)
}

/// Looks up missing channel pictures and reports each one it settles.
#[tauri::command(async)]
fn load_avatars(app: AppHandle, library: State<Library>) -> Result<(), String> {
    details::load_avatars(&library, || {
        let _ = app.emit("avatar-found", ());
    })
    .map_err(database_error)
}

/// Only called while recommendations are turned on.
#[tauri::command(async)]
fn remember_video(library: State<Library>, video: Video, music: bool) -> Result<(), String> {
    if !link::is_video_id(&video.id) {
        return Err("This is not a valid video.".into());
    }
    library
        .remember_video(&video, music)
        .map_err(database_error)
}

/// Only called while recommendations are turned on.
#[tauri::command(async)]
fn remember_search(library: State<Library>, query: &str, music: bool) -> Result<(), String> {
    library
        .remember_search(query, music)
        .map_err(database_error)
}

#[tauri::command(async)]
fn clear_history(library: State<Library>) -> Result<(), String> {
    library.clear_history().map_err(database_error)
}

#[tauri::command(async)]
fn recommendations(library: State<Library>, music: bool) -> Result<Vec<Video>, String> {
    library.recommendations(music).map_err(database_error)
}

/// Returns whether there is anything new to show.
#[tauri::command(async)]
fn refresh_recommendations(library: State<Library>, music: bool) -> Result<bool, String> {
    recommend::refresh(&library, music).map_err(database_error)
}

/// What was played last. Empty unless recommendations are turned on.
#[tauri::command(async)]
fn history(library: State<Library>, music: bool) -> Result<Vec<Video>, String> {
    library.history(music, 12).map_err(database_error)
}

/// Searches songs. Without an answer, the general search has to do.
#[tauri::command(async)]
fn search_songs(query: &str) -> Result<Vec<Video>, String> {
    match music::songs(&feed::agent(), query) {
        Ok(songs) if !songs.is_empty() => Ok(songs),
        _ => videos::search(query),
    }
}

/// Songs that go well with another one.
#[tauri::command(async)]
fn similar_songs(id: &str) -> Result<Vec<Video>, String> {
    if !link::is_video_id(id) {
        return Err("This is not a valid song.".into());
    }
    music::similar(&feed::agent(), id)
        .map_err(|error| format!("No similar songs could be loaded. {error}"))
}

fn playlist_error(error: rusqlite::Error) -> String {
    if error.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
        "You already have a playlist with this name.".into()
    } else {
        database_error(error)
    }
}

fn playlist_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the playlist a name.".into());
    }
    Ok(name)
}

#[tauri::command(async)]
fn playlists(library: State<Library>, music: bool) -> Result<Vec<Playlist>, String> {
    library.playlists(music).map_err(database_error)
}

#[tauri::command(async)]
fn create_playlist(library: State<Library>, name: &str, music: bool) -> Result<i64, String> {
    library
        .create_playlist(playlist_name(name)?, music)
        .map_err(playlist_error)
}

#[tauri::command(async)]
fn rename_playlist(library: State<Library>, id: i64, name: &str) -> Result<(), String> {
    library
        .rename_playlist(id, playlist_name(name)?)
        .map_err(playlist_error)
}

/// Moves a playlist to ChompyMusic or back.
#[tauri::command(async)]
fn move_playlist(library: State<Library>, id: i64, music: bool) -> Result<(), String> {
    library.move_playlist(id, music).map_err(playlist_error)
}

#[tauri::command(async)]
fn delete_playlist(library: State<Library>, id: i64) -> Result<(), String> {
    library.delete_playlist(id).map_err(database_error)
}

#[tauri::command(async)]
fn playlist_videos(library: State<Library>, id: i64) -> Result<Vec<Video>, String> {
    library.playlist_videos(id).map_err(database_error)
}

/// The ids of the playlists that contain a video.
#[tauri::command(async)]
fn playlists_with(library: State<Library>, video: &str) -> Result<Vec<i64>, String> {
    library.playlists_with(video).map_err(database_error)
}

#[tauri::command(async)]
fn add_to_playlist(library: State<Library>, id: i64, video: Video) -> Result<(), String> {
    if !link::is_video_id(&video.id) {
        return Err("This is not a valid video.".into());
    }
    library.add_to_playlist(id, &video).map_err(database_error)
}

#[tauri::command(async)]
fn remove_from_playlist(library: State<Library>, id: i64, video: &str) -> Result<(), String> {
    library
        .remove_from_playlist(id, video)
        .map_err(database_error)
}

/// Looks up some missing titles of a playlist. Returns how many it settled.
#[tauri::command(async)]
fn complete_playlist(library: State<Library>, id: i64) -> Result<usize, String> {
    details::complete_playlist(&library, id).map_err(database_error)
}

#[tauri::command]
fn downloads(downloads: State<Downloads>) -> Vec<Download> {
    downloads.list()
}

#[tauri::command(async)]
fn download(app: AppHandle, video: Video, music: bool, max_height: u32) -> Result<(), String> {
    if !link::is_video_id(&video.id) {
        return Err("This is not a valid video.".into());
    }
    downloads::start(&app, video, music, max_height);
    Ok(())
}

#[tauri::command(async)]
fn cancel_download(app: AppHandle, id: &str, music: bool) {
    downloads::cancel(&app, id, music);
}

/// Downloaded and own videos.
#[tauri::command(async)]
fn local_videos(library: State<Library>, folder: State<Folder>) -> Result<Vec<LocalVideo>, String> {
    library.local_videos(&folder).map_err(database_error)
}

/// Makes missing previews and reports each one.
#[tauri::command(async)]
fn make_previews(
    app: AppHandle,
    library: State<Library>,
    folder: State<Folder>,
) -> Result<(), String> {
    let Some(tools) = tools::locate() else {
        return Ok(());
    };
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|error| error.to_string())?;
    library
        .make_previews(&folder, &tools, &cache, || {
            let _ = app.emit("preview-made", ());
        })
        .map_err(database_error)
}

/// Copies videos or songs into their folder. Returns whether any were chosen.
#[tauri::command(async)]
fn add_files(window: WebviewWindow, folder: State<Folder>, music: bool) -> Result<bool, String> {
    let dialog = window.dialog().file().set_parent(&window);
    let dialog = if music {
        dialog.add_filter("Songs", &files::MUSIC_EXTENSIONS)
    } else {
        dialog.add_filter("Videos", &files::EXTENSIONS)
    };
    let files = dialog.blocking_pick_files();
    let Some(files) = files else {
        return Ok(false);
    };
    for file in files {
        let path = file.into_path().map_err(|error| error.to_string())?;
        folder
            .add(&path, music)
            .map_err(|error| format!("{} could not be copied: {error}", path.display()))?;
    }
    Ok(true)
}

#[tauri::command]
fn together(company: State<Company>) -> View {
    company.view()
}

/// Starts a session, or joins one with a code. Everything after that is
/// reported through events.
#[tauri::command]
async fn start_together(
    app: AppHandle,
    profile: Profile,
    code: Option<String>,
) -> Result<(), String> {
    let code = code
        .map(|code| together::read_code(&code).ok_or("A code has nine letters and digits."))
        .transpose()?;
    company::start(app, profile, code).await;
    Ok(())
}

#[tauri::command(async)]
fn leave_together(app: AppHandle, company: State<Company>) {
    company.leave(&app);
}

/// Asks to lead, or takes the question back.
#[tauri::command]
fn ask_to_lead(company: State<Company>, wanted: bool) {
    company.act(Action::Ask { wanted });
}

#[tauri::command]
fn answer_request(company: State<Company>, member: u8, accept: bool) {
    company.act(Action::Answer { member, accept });
}

/// Shows a video to everyone in the session. Has no effect unless this computer leads.
#[tauri::command(async)]
fn share_video(
    company: State<Company>,
    folder: State<Folder>,
    media: Option<Media>,
    file: Option<String>,
) {
    let own = media.as_ref().is_some_and(|media| media.id.is_empty());
    let file = file.filter(|_| own);
    let file = file.and_then(|file| folder.path(&file).map(|path| (file, path)));
    company.share(media, file);
}

/// Moves a video to the system's trash.
#[tauri::command(async)]
fn remove_file(folder: State<Folder>, file: &str) -> Result<(), String> {
    let path = folder.path(file).ok_or("This file no longer exists.")?;
    trash::delete(path).map_err(|error| format!("The file could not be removed: {error}"))
}

#[tauri::command(async)]
fn open_folder(app: AppHandle, folder: State<Folder>, music: bool) -> Result<(), String> {
    let path = folder.create(music)?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|error| error.to_string())
}

/// Asks for the export files and reads them. Returns nothing if the user cancels.
#[tauri::command(async)]
fn import_library(
    window: WebviewWindow,
    library: State<Library>,
) -> Result<Option<Summary>, String> {
    let files = window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("ZIP file", &["zip"])
        .blocking_pick_files();
    let Some(files) = files else { return Ok(None) };
    let mut export = import::Export::default();
    for file in files {
        let path = file.into_path().map_err(|error| error.to_string())?;
        export.read(&path)?;
    }
    if export.is_empty() {
        return Err("There are no subscriptions or playlists in this file.".into());
    }
    export.save(&library).map(Some).map_err(database_error)
}

/// Opens the export page in the browser. Signing in happens there, never in the app.
#[tauri::command]
fn open_export_page(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(
            "https://takeout.google.com/takeout/custom/youtube",
            None::<&str>,
        )
        .map_err(|error| error.to_string())
}

/// The app had another name at first, and with it another folder.
fn adopt_old_library(folder: &Path) {
    let old = folder.with_file_name("io.github.f14v1o.hairohr");
    let (old, new) = (old.join("library.db"), folder.join("library.db"));
    if old.exists() && !new.exists() {
        if let Err(error) = std::fs::rename(&old, &new) {
            eprintln!("The previous library could not be moved: {error}");
        }
    }
}

/// Without its GPU renderer, WebKit draws translucent areas without blurring
/// what is behind them, which makes text on top hard to read.
#[tauri::command]
fn can_blur() -> bool {
    let disabled = |name| std::env::var_os(name).is_some_and(|value| value != "0");
    !disabled("WEBKIT_DISABLE_DMABUF_RENDERER") && !disabled("WEBKIT_DISABLE_COMPOSITING_MODE")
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
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Player::default())
        .manage(Downloads::default())
        .manage(Company::default())
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            std::fs::create_dir_all(&folder)?;
            adopt_old_library(&folder);
            programs::set_folders(app.handle())?;
            app.manage(Folder::locate(app.handle())?);
            app.manage(Library::open(&folder.join("library.db"))?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_tools,
            prepare_programs,
            can_update,
            check_update,
            install_update,
            video_id,
            search_videos,
            comments,
            play,
            stop,
            control,
            set_video_bounds,
            channels,
            subscribe,
            unsubscribe,
            feed,
            refresh_feed,
            channel_videos,
            load_avatars,
            remember_video,
            remember_search,
            clear_history,
            recommendations,
            refresh_recommendations,
            history,
            search_songs,
            similar_songs,
            playlists,
            create_playlist,
            rename_playlist,
            move_playlist,
            delete_playlist,
            playlist_videos,
            playlists_with,
            add_to_playlist,
            remove_from_playlist,
            complete_playlist,
            together,
            start_together,
            leave_together,
            ask_to_lead,
            answer_request,
            share_video,
            downloads,
            download,
            cancel_download,
            local_videos,
            make_previews,
            add_files,
            remove_file,
            open_folder,
            import_library,
            open_export_page,
            can_blur,
            overlay::show_overlay,
            overlay::close_overlay,
            overlay::expand_overlay
        ])
        .on_window_event(|window, event| {
            // The app ends with its main window, whatever else is open.
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                overlay::close(window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("Chompy failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Player>().stop();
                app.state::<Downloads>().cancel_all();
                let company = app.state::<Company>();
                if company.is_active() {
                    company.leave(app);
                    // Otherwise the others only notice after a while.
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
            }
        });
}
