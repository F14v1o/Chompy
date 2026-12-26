<img src="app-icon.png" alt="" width="160">

# Chompy

Lightweight, distraction-free video player for Windows and Linux. No account, no ads, no Shorts.

Search or paste a link, and the video plays inside the app. Nothing else is shown next to it: no recommendations, no comments, no autoplay.

- **Home:** Subscribe to channels without an account. Their new videos appear on the start page, newest first and without Shorts.
- **Mini player:** Keep a video playing in the corner while you browse.
- **Playlists:** Save videos with the plus on a thumbnail or below the player.
- **Import:** Bring your subscriptions and playlists with you, using the ZIP file from Google Takeout. The export contains no video titles, so Chompy looks them up when you open a playlist.
- **Light and dark mode**

Status: early development. History is not available yet.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Space or K | Play or pause |
| Left, Right | Seek 5 seconds |
| J, L | Seek 10 seconds |
| Up, Down | Volume |
| M | Mute |
| F or double-click | Full screen |
| I | Mini player |
| Esc | Leave full screen, then go back |

## Requirements

Chompy relies on three programs that must be installed: `mpv`, `yt-dlp` and a JavaScript runtime (`deno`, `quickjs` or `node`). If something is missing, the app shows the matching install command.

| System | Command |
| --- | --- |
| Arch | `sudo pacman -S mpv yt-dlp yt-dlp-ejs deno` |
| Windows | `winget install yt-dlp.yt-dlp DenoLand.Deno shinchiro.mpv` |

## Run from source

You also need Rust, Node.js 22.12 or later and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). On Arch:

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg rust nodejs npm
```

Then:

```sh
npm install
npm run tauri dev
```

Tests: run `cargo test` in `src-tauri`. Add `-- --include-ignored` for the test that needs mpv.

## Structure

| File | Purpose |
| --- | --- |
| `src/App.tsx` | Window frame, search and navigation |
| `src/Sidebar.tsx` | Navigation and list of channels |
| `src/Feed.tsx` | Start page with new videos |
| `src/Channels.tsx` | Channel list and channel page |
| `src/Playlists.tsx` | Playlist overview and playlist page |
| `src/Save.tsx` | Puts videos into playlists |
| `src/Videos.tsx` | Videos as a grid or as rows |
| `src/SettingsPage.tsx` | Import and appearance |
| `src/Watch.tsx` | Video view and mini player |
| `src/WindowControls.tsx` | Buttons to minimize, maximize and close |
| `src/Controls.tsx` | Player controls |
| `src/Legal.tsx` | Legal page |
| `src-tauri/src/link.rs` | Validates links and extracts the video ID |
| `src-tauri/src/videos.rs` | Searches with yt-dlp and filters out Shorts |
| `src-tauri/src/feed.rs` | Looks for new videos of subscribed channels |
| `src-tauri/src/library.rs` | Stores subscriptions in a local database |
| `src-tauri/src/playlists.rs` | Stores playlists in the same database |
| `src-tauri/src/import.rs` | Reads the ZIP file from Google Takeout |
| `src-tauri/src/details.rs` | Looks up channel pictures and video titles |
| `src-tauri/src/tools.rs` | Finds mpv, yt-dlp and the JavaScript runtime |
| `src-tauri/src/player.rs` | Runs mpv and reports its state |
| `src-tauri/src/ipc.rs` | Sends commands to mpv |
| `src-tauri/src/video_window.rs` | Embeds the video into the app window |

GitHub Actions builds the packages on every push to `main`. They are listed under "Artifacts" of each run.

## Your data

Subscriptions and playlists stay on your computer, in a single file:

| System | File |
| --- | --- |
| Linux | `~/.local/share/io.github.f14v1o.chompy/library.db` |
| Windows | `%APPDATA%\io.github.f14v1o.chompy\library.db` |

## Legal

Chompy is an independent, unofficial project. It is not affiliated with, endorsed by or reviewed by Google LLC or YouTube. YouTube is a trademark of Google LLC. The app does not store or distribute any videos itself. All content belongs to its respective rights holders. Users are responsible for complying with applicable law and the terms of the services they use. The software is provided without warranty of any kind.
