<img src="app-icon.png" alt="" width="160">

# HaiRohr

Lightweight, distraction-free video player for Windows and Linux. No account, no ads, no Shorts.

Search or paste a link, and the video plays inside the app. Nothing else is shown next to it: no recommendations, no comments, no autoplay. Subscribe to channels without an account, and their new videos appear on the start page, newest first and without Shorts. Light and dark mode are included.

Status: early development. Playlists, history and importing subscriptions are not available yet.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Space or K | Play or pause |
| Left, Right | Seek 5 seconds |
| J, L | Seek 10 seconds |
| Up, Down | Volume |
| M | Mute |
| F or double-click | Full screen |
| Esc | Leave full screen, then go back |

## Requirements

HaiRohr relies on three programs that must be installed: `mpv`, `yt-dlp` and a JavaScript runtime (`deno`, `quickjs` or `node`). If something is missing, the app shows the matching install command.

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
| `src/App.tsx` | Start page and search |
| `src/Subscriptions.tsx` | Feed and list of channels |
| `src/Watch.tsx` | Video view |
| `src/Controls.tsx` | Player controls |
| `src/Legal.tsx` | Legal page |
| `src-tauri/src/link.rs` | Validates links and extracts the video ID |
| `src-tauri/src/videos.rs` | Searches with yt-dlp and filters out Shorts |
| `src-tauri/src/feed.rs` | Looks for new videos of subscribed channels |
| `src-tauri/src/library.rs` | Stores subscriptions in a local database |
| `src-tauri/src/tools.rs` | Finds mpv, yt-dlp and the JavaScript runtime |
| `src-tauri/src/player.rs` | Runs mpv and reports its state |
| `src-tauri/src/ipc.rs` | Sends commands to mpv |
| `src-tauri/src/video_window.rs` | Embeds the video into the app window |

GitHub Actions builds the packages on every push to `main`. They are listed under "Artifacts" of each run.

## Your data

Subscriptions stay on your computer, in a single file:

| System | File |
| --- | --- |
| Linux | `~/.local/share/io.github.f14v1o.hairohr/library.db` |
| Windows | `%APPDATA%\io.github.f14v1o.hairohr\library.db` |

## Legal

HaiRohr is an independent, unofficial project. It is not affiliated with, endorsed by or reviewed by Google LLC or YouTube. YouTube is a trademark of Google LLC. The app does not store or distribute any videos itself. All content belongs to its respective rights holders. Users are responsible for complying with applicable law and the terms of the services they use. The software is provided without warranty of any kind.
