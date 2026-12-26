# Programs that come with Chompy

Chompy starts these programs as separate processes. They are not part of its own code, and their licenses are in this folder.

| Program | Where | License | Source code |
| --- | --- | --- | --- |
| mpv 0.41.0 | Windows | GPL-2.0-or-later | https://github.com/mpv-player/mpv/tree/v0.41.0 |
| FFmpeg 8.0, reduced | Windows | LGPL-2.1-or-later | https://github.com/FFmpeg/FFmpeg/tree/n8.0, built with `scripts/build-ffmpeg.sh` |
| mpv, FFmpeg and their libraries from Ubuntu 22.04 | AppImage | GPL-2.0-or-later, GPL-3.0-or-later and others | https://packages.ubuntu.com/source/jammy/mpv, https://packages.ubuntu.com/source/jammy/ffmpeg |
| QuickJS-ng 0.18.0 | All packages | MIT | https://github.com/quickjs-ng/quickjs/tree/v0.18.0 |

On first start, Chompy downloads yt-dlp from https://github.com/yt-dlp/yt-dlp/releases and keeps it up to date. Its source code is in the public domain (Unlicense). The finished program also contains parts under other licenses, which are listed in its download.

The deb and rpm packages use mpv and FFmpeg from the distribution.
