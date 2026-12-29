#!/bin/sh
# Turns the archive that the Tauri CLI creates for Arch into a package that can
# be installed. Usage: build-arch-package.sh FILE. Needs Docker.
set -eu

source=$(realpath "src-tauri/target/${PROFILE:-release}/bundle/pacman")
folder=$(mktemp -d)
docker run --rm --network none -v "$source:/source:ro" -v "$folder:/output" \
    archlinux:base-devel sh -euc '
        # makepkg refuses to run as root.
        useradd --create-home builder
        cp /source/PKGBUILD /source/*.tar.gz /home/builder
        chown -R builder /home/builder
        cd /home/builder
        # The dependencies are only needed for running the app.
        su builder -c "PKGEXT=.pkg.tar.zst makepkg --nodeps"
        cp ./*.pkg.tar.zst /output
    '
cp "$folder"/*.pkg.tar.zst "$1"
