#!/bin/sh
# Builds a small ffmpeg for Windows that can only join picture and sound. The
# usual builds contain every codec and are more than thirty times as large.
# Runs on Linux with gcc-mingw-w64-x86-64 and nasm. Usage: build-ffmpeg.sh OUTPUT
set -eu

version=n8.0
sum=dd4030dbfdc34d9ff255a116bdd1caade42500ac2981efa27f8b151cc54c7b9e
output=$(realpath "$1")
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
cd "$folder"

curl -fsSL "https://codeload.github.com/FFmpeg/FFmpeg/tar.gz/refs/tags/$version" -o source.tar.gz
echo "$sum  source.tar.gz" | sha256sum --check --quiet
tar -xzf source.tar.gz --strip-components=1

target=${FFMPEG_TARGET:-"--enable-cross-compile --target-os=mingw32 --arch=x86_64 --cross-prefix=x86_64-w64-mingw32-"}
# shellcheck disable=SC2086 # The options are meant to be split.
./configure $target \
    --disable-everything --disable-autodetect --disable-network --disable-doc \
    --disable-debug --disable-ffplay --disable-ffprobe --disable-avdevice \
    --disable-swscale --enable-small --extra-ldflags=-static \
    --enable-protocol=file,pipe \
    --enable-demuxer=mov,matroska,aac,ac3,eac3,ogg \
    --enable-muxer=mp4,mov,matroska,webm \
    --enable-parser=aac,ac3,av1,h264,hevc,opus,vorbis,vp8,vp9 \
    --enable-bsf=aac_adtstoasc,av1_metadata,extract_extradata,h264_mp4toannexb,vp9_superframe \
    >/dev/null
make -j"$(nproc)" >/dev/null 2>&1
find . -maxdepth 1 -name 'ffmpeg' -o -maxdepth 1 -name 'ffmpeg.exe' | xargs -I{} cp {} "$output/"
