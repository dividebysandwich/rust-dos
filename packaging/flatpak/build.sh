#!/bin/bash
# Build the Flatpak bundle of rust-dos from a release's Linux -compat
# tarball, for this machine's architecture:
#
#   packaging/flatpak/build.sh rust-dos-<version>-linux-x86_64-compat.tar.gz out.flatpak
#
# It needs flatpak and flatpak-builder, and installs the runtime and the
# SDK from Flathub for the user running it. A version and a date
# (2026-12-31) can follow for a tarball of another release than the one
# checked out. Without them, or where they are empty, they are
# Cargo.toml's version and the date of the commit checked out.
set -euo pipefail

if [ $# -lt 2 ] || [ $# -gt 4 ]; then
    echo "Usage: $0 TARBALL OUTPUT.flatpak [VERSION [DATE]]" >&2
    exit 2
fi
TARBALL=$(realpath "$1")
OUTPUT=$(realpath "$2")
HERE=$(dirname "$(realpath "$0")")
ROOT=$(realpath "$HERE/../..")
ID=io.github.dividebysandwich.rust-dos
FLATHUB=https://dl.flathub.org/repo/flathub.flatpakrepo

VERSION=${3:-$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n1)}
DATE=${4:-$(git -C "$ROOT" log -1 --format=%cs)}

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cp "$HERE/$ID.yml" "$ROOT/packaging/linux/rust-dos.desktop" "$ROOT/packaging/linux/rust-dos.png" "$WORK/"
cp "$TARBALL" "$WORK/rust-dos.tar.gz"
sed -e "s/@VERSION@/$VERSION/" -e "s/@DATE@/$DATE/" "$HERE/$ID.metainfo.xml" > "$WORK/$ID.metainfo.xml"

cd "$WORK"
flatpak remote-add --user --if-not-exists flathub "$FLATHUB"
# --disable-rofiles-fuse: without it the build needs FUSE.
flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse \
    --default-branch=stable --repo=repo build "$ID.yml"
# With --runtime-repo, installing the bundle fetches the runtime from
# Flathub where the system has no Flathub remote yet.
flatpak build-bundle --runtime-repo="$FLATHUB" repo "$OUTPUT" "$ID" stable
