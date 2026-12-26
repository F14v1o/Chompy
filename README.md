# HaiRohr

Lightweight, distraction-free video player for Windows and Linux. No account, no ads, no Shorts.

Status: stage 1, the player test. Paste a video link and the video plays in its own window.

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

Tests: run `cargo test` in `src-tauri`.

## Structure

| File | Purpose |
| --- | --- |
| `src/App.tsx` | Interface |
| `src/Legal.tsx` | Legal page |
| `src-tauri/src/link.rs` | Validates links and extracts the video ID |
| `src-tauri/src/tools.rs` | Finds mpv, yt-dlp and the JavaScript runtime |
| `src-tauri/src/player.rs` | Runs mpv and reports its state |

GitHub Actions builds the packages on every push to `main`. They are listed under "Artifacts" of each run.

## Legal

HaiRohr is an independent, unofficial project. It is not affiliated with, endorsed by or reviewed by Google LLC or YouTube. YouTube is a trademark of Google LLC. The app does not store or distribute any videos itself. All content belongs to its respective rights holders. Users are responsible for complying with applicable law and the terms of the services they use. The software is provided without warranty of any kind.
