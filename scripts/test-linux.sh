#!/bin/sh
# Installs the finished package on Arch, Debian, Ubuntu or Fedora and uses the
# app: a video, a song and the floating player. Runs as root in a throwaway
# container with the folder /test, which holds the package. With a newer one and
# latest.json next to it, the app also has to update itself (only for Arch).
set -eu

if command -v pacman >/dev/null; then
    pacman -Syu --noconfirm --noprogressbar xorg-server-xvfb openbox xdotool imagemagick \
        python sudo polkit ttf-dejavu mesa >/dev/null
    pacman -U --noconfirm --noprogressbar /test/old.pkg.tar.zst >/dev/null
elif command -v apt-get >/dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update >/dev/null
    apt-get install -y xvfb openbox xdotool imagemagick python3 sudo dbus-daemon procps \
        fonts-dejavu-core >/dev/null 2>&1
    apt-get install -y /test/*.deb >/dev/null
else
    fusion=https://mirrors.rpmfusion.org/free/fedora
    dnf install -y "$fusion/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm" >/dev/null
    dnf install -y --allowerasing xorg-x11-server-Xvfb openbox xdotool ImageMagick python3 sudo \
        util-linux dbus-daemon procps-ng dejavu-sans-fonts /test/*.rpm >/dev/null
fi
. /etc/os-release
echo "ok: installed on $PRETTY_NAME"
if ldd /usr/bin/chompy | grep "not found"; then exit 1; fi

# Nobody can type a password here.
useradd --create-home tester
echo "tester ALL=(ALL) NOPASSWD: ALL" >/etc/sudoers.d/tester
printf '#!/bin/sh\nexec sudo "$@"\n' >/usr/bin/pkexec

mkdir -p /test/screenshots
chmod 777 /test/screenshots
cat >/tmp/run.sh <<'RUN'
set -eu
export DISPLAY=:9 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
mkdir -p ~/Videos/Chompy/Music
mpv --no-config --ovc=mpeg4 --o="$HOME/Videos/Chompy/Test clip.mp4" \
    "av://lavfi:testsrc=duration=120:size=1280x720:rate=30" >/dev/null
mpv --no-config --o="$HOME/Videos/Chompy/Music/Test song.m4a" \
    "av://lavfi:sine=duration=300" >/dev/null
# Some versions report a monitor of this size, whatever they are told.
Xvfb :9 -screen 0 1280x1024x24 >/dev/null 2>&1 &
sleep 1
openbox >/dev/null 2>&1 &
(cd /test && python3 -m http.server 8899 --bind 127.0.0.1 >/dev/null 2>&1) &
shot() { import -window root "/test/screenshots/$1.png"; }
click() { xdotool mousemove "$1" "$2" click 1; }
# The log of a failed test also holds the screen, as a small picture.
fail() {
    echo "$1"
    shot failed
    cat /tmp/chompy.log
    pgrep -a mpv || echo "mpv is not running."
    find ~/Videos/Chompy -type f -size +0
    echo "screen:"
    convert /test/screenshots/failed.png -resize 50% -quality 50 jpg:- | base64
    exit 1
}
plays() {
    for _ in $(seq 20); do
        pgrep -a mpv | grep -q "$1" && return
        sleep 1
    done
    return 1
}
start() {
    chompy >>/tmp/chompy.log 2>&1 &
    sleep "$1"
    xdotool search --name '^Chompy$' windowmove 0 0
    sleep 1
}
start 45
shot start

# The floating player is off at first. Its switch is stored by the page.
pkill -x chompy
sleep 2
python3 - <<'PYTHON'
import pathlib, sqlite3
found = [*pathlib.Path.home().glob(".local/share/io.github.f14v1o.chompy/localstorage/*.localstorage")]
for file in found:
    with sqlite3.connect(file) as storage:
        storage.execute("INSERT OR REPLACE INTO ItemTable VALUES ('overlay', ?)", ("on".encode("utf-16-le"),))
assert found, "The settings were not found."
PYTHON
start 15

click 126 268
sleep 5
shot downloads
click 433 384
plays "Test clip" || fail "The video does not play."
sleep 3
shot playing
echo "ok: the clip plays"
click 57 21
sleep 2
shot back

click 126 78
sleep 2
click 126 222
sleep 3
shot songs
click 367 385
plays "Test song" || fail "The song does not play."
sleep 3
shot song
echo "ok: the song plays"

player() { xdotool search --onlyvisible --name '^ChompyMusic$' 2>/dev/null; }
# How many different colors the floating player shows. An empty one has few.
colors() {
    shot "$1"
    convert "/test/screenshots/$1.png" -crop "284x104+$X+$Y" +repage -format %k info:
}
[ -z "$(player)" ] || fail "The floating player is there too early."
xdotool search --onlyvisible --name '^Chompy$' windowminimize
sleep 6
[ -n "$(player)" ] || fail "The floating player does not appear."
eval "$(xdotool getwindowgeometry --shell "$(player)")"
xdotool mousemove $((X + 140)) $((Y + 45))
sleep 1
echo "The floating player is at $X, $Y on a screen of $(xdotool getdisplaygeometry)"
before=$(colors player)
click $((X + 190)) $((Y + 77))
sleep 2
after=$(colors player-seek)
echo "Colors of the floating player: $before, after seeking $after"
[ "$before" -gt 20 ] && [ "$after" -gt $((before / 2)) ] || fail "The floating player is not drawn completely."
click $((X + 264)) $((Y + 27))
sleep 3
shot opened
[ -z "$(player)" ] || fail "The floating player stays."
xdotool search --onlyvisible --name '^Chompy$' >/dev/null || fail "Chompy does not come back."
echo "ok: the floating player works"
pkill -x chompy
sleep 2
if pgrep -x mpv >/dev/null; then fail "The song goes on without the app."; fi
[ -e /test/latest.json ] || exit 0
start 20
click 1105 157
for _ in $(seq 60); do
    pacman -Q chompy | grep -q "99.0.0" && break
    sleep 1
done
sleep 10
shot updated
cat /tmp/chompy.log
pacman -Q chompy | grep "99.0.0"
echo "ok: the new version is installed"
# The old process ends and a new one starts in its place.
readlink "/proc/$(pgrep -x chompy | head -1)/exe" | grep -x /usr/bin/chompy
echo "ok: the new version runs"
RUN
timeout 300 su tester -c "dbus-run-session sh /tmp/run.sh"
