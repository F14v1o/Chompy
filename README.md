<img src="app-icon.png" alt="" width="160">

# Chompy

Lightweight, calm video player for Windows and Linux. No account needed, no Shorts.

Search or paste a link, and the video plays inside the app. Nothing else is shown next to it: no comments, no suggestions, no autoplay.

- **Home:** Subscribe to channels without an account. Their new videos appear on the start page, newest first and without Shorts.
- **Mini player:** Keep a video playing in the corner while you browse.
- **Playlists:** Save videos with the plus on a thumbnail or below the player.
- **Import:** Bring your subscriptions and playlists with you, using the ZIP file from Google Takeout. The export contains no video titles, so Chompy looks them up when you open a playlist.
- **Recommendations:** Off by default. When turned on in Settings, Home gets a second list with videos related to what you watch and search. The history for this stays on your computer.
- **Own videos:** Put your own files into the folder `Chompy` inside your videos folder, and they show up in the app.
- **Watch together:** Up to five people watch in sync with a code of nine characters. One person leads, and others can ask to take over. It also works with your own videos.
- **Profile:** A name and picture that are stored on your computer and only shown to people you watch together with.
- **Updates:** Chompy tells you about new versions and installs them when you want. This can be turned off.
- **Light and dark mode** with seven accent colors

Status: early development. There is no public release yet.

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

## Install

The finished packages contain everything they need. On first start, the app downloads yt-dlp, which finds the videos, and keeps it up to date by itself.

| System | Package |
| --- | --- |
| Windows | `.exe` |
| Arch and all other distributions | `.AppImage` |
| Debian, Ubuntu, Mint | `.deb`, or `.AppImage` |
| Fedora | `.rpm` with mpv and ffmpeg from RPM Fusion, or `.AppImage` |

## Run from source

You need Rust, Node.js 22.12 or later, mpv, ffmpeg, a JavaScript runtime (`deno`, `quickjs` or `node`) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). On Arch:

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg rust nodejs npm mpv ffmpeg
```

Then:

```sh
npm install
npm run tauri dev
```

Tests: run `cargo test` in `src-tauri`. Add `-- --include-ignored` for the tests that need mpv, ffmpeg or the internet.

Copies built this way do not update themselves. Use `git pull` instead.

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
| `src/Recommended.tsx` | Recommendations on the start page |
| `src/Downloads.tsx` | Downloads and own videos |
| `src/Together.tsx` | Watching together |
| `src/Profile.tsx` | Name and picture |
| `src/Updates.tsx` | Notice about new versions |
| `src/SettingsPage.tsx` | Import, appearance and other settings |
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
| `src-tauri/src/recommend.rs` | Collects recommendations |
| `src-tauri/src/downloads.rs` | Downloads videos one after another |
| `src-tauri/src/files.rs` | Lists the video folder and makes previews |
| `src-tauri/src/together.rs` | Encrypted connection between the people in a session |
| `src-tauri/src/company.rs` | Keeps playback in sync in a session |
| `src-tauri/src/programs.rs` | Finds the included programs and keeps yt-dlp up to date |
| `src-tauri/src/updates.rs` | Installs new versions of the app |
| `src-tauri/src/tools.rs` | Finds mpv, yt-dlp and the JavaScript runtime |
| `src-tauri/src/player.rs` | Runs mpv and reports its state |
| `src-tauri/src/ipc.rs` | Sends commands to mpv |
| `src-tauri/src/video_window.rs` | Embeds the video into the app window |

GitHub Actions builds the packages on every push to `main`. They are listed under "Artifacts" of each run. A second workflow installs the app on Windows, plays a video and updates it.

## Publish a version

Once, before the first release:

1. Run `npx @tauri-apps/cli signer generate -w ~/chompy.key` and keep the file and its password safe. Without them, installed copies can never be updated again. Do not commit the key.
2. In the repository settings under "Secrets and variables", "Actions", add the secrets `TAURI_SIGNING_PRIVATE_KEY` (content of `chompy.key`) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and the variable `UPDATE_PUBLIC_KEY` (content of `chompy.key.pub`).

For every version:

1. Run the workflow "Check signing keys" once after changing a key. Raise the version in `package.json` and commit it.
2. Push a matching tag, for example `v0.2.0`. GitHub Actions creates a draft release with signed packages.
3. Check the draft and publish it. Installed copies find it within six hours. They can only read it if the repository is public.

## Your data

Subscriptions, playlists and history stay on your computer, in a single file:

| System | File |
| --- | --- |
| Linux | `~/.local/share/io.github.f14v1o.chompy/library.db` |
| Windows | `%APPDATA%\io.github.f14v1o.chompy\library.db` |

Watching together connects the computers directly where possible, and through public relays of the [iroh](https://www.iroh.computer) project otherwise. The connection is end-to-end encrypted. The people in a session can find out each other's IP address, so only share the code with people you trust.

## Free of charge

Chompy is a free hobby project. It costs nothing, contains nothing to buy, and does not accept donations or payments.

## Legal

- **Unaffiliated:** Chompy is an independent, unofficial project. It is not affiliated with, endorsed by or reviewed by Google LLC or YouTube. YouTube is a trademark of Google LLC. The project claims no rights to that name, to the service or to any videos.
- **Content:** The app does not come with any videos and does not publish any. All content belongs to its respective rights holders. Only save videos when you have the right to do so.
- **Your responsibility:** You use the app at your own risk. You are responsible for complying with applicable law and the terms of the services you use.
- **No warranty:** The software is provided as is, without warranty of any kind. To the extent permitted by law, the author is not liable for damages that arise from its use.

## License

Copyright (C) 2026 F14v1o

The code of Chompy is available under the [GNU General Public License, version 3](LICENSE). The programs that come with the finished packages have their own licenses, which are listed in [licenses](licenses/README.md).
