#!/bin/sh
# Makes the package's two orig tarballs. See debian/README.source.
#
#   debian/make-orig.sh SOURCE VERSION
set -eu

[ $# -eq 2 ] || { sed -n '2,4s/^# \{0,1\}//p' "$0"; exit 2; }
source=$(realpath "$1")
version=$2
debian=$(realpath "$(dirname "$0")")
above=$(realpath "$debian/../..")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

pack() {
    tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$date" \
        -C "$work" -cJf "$above/$2" "$1"
    echo "$above/$2"
}

date=$(git -C "$source" log -1 --format=%ct)
tree=rust-dos-$version
git -C "$source" archive --prefix="$tree/" HEAD | tar -x -C "$work"

cargo vendor --locked --manifest-path "$work/$tree/Cargo.toml" "$work/all" > /dev/null
python3 "$debian/bundle-crates.py" "$work/all" "$work/rust-vendor"
pack rust-vendor "rust-dos_$version.orig-rust-vendor.tar.xz"

# This folder, and the files that debian/copyright excludes.
rm -rf "${work:?}/$tree/debian"
sed -n '/^Files-Excluded:/,/^[^ ]/{/^ /p}' "$debian/copyright" |
    while read -r path; do
        [ -e "$work/$tree/$path" ] || { echo "not there: $path" >&2; exit 1; }
        rm -r "${work:?}/$tree/$path"
    done
pack "$tree" "rust-dos_$version.orig.tar.xz"
