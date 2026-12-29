<img src="app-icon.png" alt="" width="160">

# Chompy

Lightweight, calm video player for Windows and Linux. No account needed, no Shorts.

Search or paste a link, and the video plays inside the app. Nothing else is shown next to it: no suggestions, no autoplay, and no comments unless you turn them on for a video. A switch turns the app into **ChompyMusic**, a layout made for songs.

## Download

| System | File |
| --- | --- |
| Windows | [Chompy-Windows.exe](https://github.com/F14v1o/Chompy/releases/latest/download/Chompy-Windows.exe) |
| Arch | [Chompy-Arch.pkg.tar.zst](https://github.com/F14v1o/Chompy/releases/latest/download/Chompy-Arch.pkg.tar.zst) |
| Debian, Ubuntu, Mint | [Chompy-Debian.deb](https://github.com/F14v1o/Chompy/releases/latest/download/Chompy-Debian.deb) |
| Fedora | [Chompy-Fedora.rpm](https://github.com/F14v1o/Chompy/releases/latest/download/Chompy-Fedora.rpm), needs mpv and ffmpeg from RPM Fusion |
| Any other Linux | [Chompy-Linux.AppImage](https://github.com/F14v1o/Chompy/releases/latest/download/Chompy-Linux.AppImage) |

**Windows:** Open the file and follow the steps. Windows may warn that the publisher is unknown, because the installer has no paid certificate. "More info" and "Run anyway" continue.

**Arch:** Run this in the folder with the file:

```sh
sudo pacman -U Chompy-Arch.pkg.tar.zst
```

**AppImage:** Allow the file to run, then open it:

```sh
chmod +x Chompy-Linux.AppImage
./Chompy-Linux.AppImage
```

Everything the app needs is included or installed along with it. On first start, it fetches yt-dlp, which finds the videos, and keeps it up to date by itself. Chompy also tells you about its own new versions.

## Features

- **Home:** Subscribe to channels without an account. Their new videos appear on the start page, newest first and without Shorts.
- **Tabs:** Keep several pages open. The tabs of Chompy and ChompyMusic are grouped, and one thing plays at a time.
- **Mini player:** Keep a video playing in the corner while you browse.
- **Comments:** Off for every video. A switch below the player loads them for the video you are watching.
- **Playlists:** Save videos with the plus on a thumbnail or below the player.
- **Import:** Bring your subscriptions and playlists with you, using the ZIP file from Google Takeout. The export contains no video titles, so Chompy looks them up when you open a playlist.
- **Recommendations:** Off by default. When turned on in Settings, Home gets a second list with videos related to what you watch and search. The history for this stays on your computer.
- **Own videos:** Put your own files into the folder `Chompy` inside your videos folder, and they show up in the app.
- **Watch together:** Up to five people watch in sync with a code of nine characters. One person leads, and others can ask to take over. It also works with your own videos.
- **ChompyMusic:** See below.
- **Profile:** A name and picture that are stored on your computer and only shown to people you watch together with.
- **Updates:** Chompy tells you about new versions and installs them when you want. This can be turned off.
- **Light and dark mode** with seven accent colors

## ChompyMusic

The switch at the top of the sidebar changes to a layout for songs, with covers, a queue and a player along the bottom. Only the sound is loaded.

- **Large view:** Click the cover in the player to see the song in large, with a still picture and never a video. The player and the queue stay in reach.
- **Shared and separate:** Your channels are the same in both. Playlists, recommendations and own files are separate. When you save a video in Chompy, it asks where the video belongs. Whole playlists can be moved from one to the other.
- **Similar songs:** When the queue ends, songs like the last one follow. This can be turned off in Settings.
- **Floating mini player:** Off by default. When turned on in Settings, a small player stays on top of other windows while Chompy is minimized, or whenever you use another window. It grows a little under the pointer and then lets you skip, seek and return to the app. It stays where you drag it.
- **Listen together:** The sessions of Watch together work with songs too.
- **Own songs:** Put them into the folder `Chompy/Music` inside your videos folder.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Space or K | Play or pause |
| Left, Right | Seek 5 seconds |
| J, L | Seek 10 seconds |
| Up, Down | Volume |
| M | Mute |
| F or double-click | Full screen |
| F in ChompyMusic | Large view of the song |
| I | Mini player |
| Esc | Leave full screen or the large view, then go back |
| Shift+P, Shift+N | Previous or next song |
| Ctrl+T, Ctrl+W | New tab, close tab |
| Ctrl+Tab, Ctrl+Shift+Tab | Next or previous tab |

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

## Your data

Subscriptions, playlists and history stay on your computer, in a single file:

| System | File |
| --- | --- |
| Linux | `~/.local/share/io.github.f14v1o.chompy/library.db` |
| Windows | `%APPDATA%\io.github.f14v1o.chompy\library.db` |

There is no server of Chompy, and nothing about you is collected. Searching, pictures and playback connect your computer directly to YouTube, which sees your IP address, as it would in a browser. yt-dlp and new versions of the app come from GitHub.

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
