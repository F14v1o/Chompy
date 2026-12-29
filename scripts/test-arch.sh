#!/bin/sh
# Installs the packed app on Arch, plays a video in it and lets it update
# itself. Runs as root in a throwaway container with the folder /test, which
# holds old.pkg.tar.zst, new.pkg.tar.zst and latest.json.
set -eu

pacman -Syu --noconfirm --noprogressbar xorg-server-xvfb openbox xdotool imagemagick \
    python sudo polkit ttf-dejavu mesa >/dev/null
pacman -U --noconfirm --noprogressbar /test/old.pkg.tar.zst >/dev/null
pacman -Q chompy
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
mkdir -p ~/Videos/Chompy
mpv --no-config --ovc=mpeg4 --o="$HOME/Videos/Chompy/Test clip.mp4" \
    "av://lavfi:testsrc=duration=120:size=1280x720:rate=30" >/dev/null
Xvfb :9 -screen 0 1280x820x24 >/dev/null 2>&1 &
sleep 1
openbox >/dev/null 2>&1 &
(cd /test && python -m http.server 8899 --bind 127.0.0.1 >/dev/null 2>&1) &
chompy >/tmp/chompy.log 2>&1 &
shot() { import -window root "/test/screenshots/$1.png"; }
sleep 45
xdotool search --name '^Chompy$' windowmove 0 0
sleep 1
shot start
xdotool mousemove 110 237 click 1
sleep 5
shot downloads
xdotool mousemove 430 340 click 1
sleep 6
shot playing
pgrep -a mpv | grep -q "Test clip" || { echo "The video does not play."; cat /tmp/chompy.log; exit 1; }
echo "ok: the clip plays"
xdotool mousemove 60 27 click 1
sleep 2
shot back
xdotool mousemove 1104 123 click 1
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
