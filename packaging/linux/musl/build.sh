#!/bin/sh
# Builds the musl packages: the program's tarball and the libretro core's
# zip. It runs as root in an Alpine container with the checkout as the
# current directory, and writes to out/ there:
#
#   docker run --rm -v "$PWD:/src" -w /src alpine:3.22 \
#     sh packaging/linux/musl/build.sh dev
#
# The argument is the version in the packages' names. Everything else
# it makes goes to $WORK (default /tmp/musl-build), in the container.
#
# The release workflow runs it this way, rather than in a container job,
# because GitHub's JavaScript actions don't run in Alpine on ARM runners.
# A package works with the musl it was built with and later ones, so the
# image is one of the oldest releases of Alpine still supported.
set -eu

VERSION=$1
WORK=${WORK:-/tmp/musl-build}
# The release the other packages have (.github/actions/sdl3/action.yml).
SDL_VERSION=3.4.20
ARCH=$(uname -m)
SRC=$PWD
mkdir -p "$WORK" out

# The headers of the backends SDL3 loads at run time, as the SDL3 action
# installs them on Ubuntu, and what the programs and the core need.
apk add --no-cache \
    build-base cmake curl git linux-headers lld pkgconf rustup tar zip \
    libx11-dev libxext-dev libxrandr-dev libxcursor-dev libxi-dev \
    libxscrnsaver-dev libxfixes-dev libxtst-dev libxkbcommon-dev \
    wayland-dev wayland-protocols libdecor-dev mesa-dev libdrm-dev \
    alsa-lib-dev pulseaudio-dev pipewire-dev dbus-dev eudev-dev

# The checkout belongs to another user than the container's root, and the
# programs would report `commit unknown`.
git config --global --add safe.directory "$SRC"

rustup-init -y --no-modify-path --profile minimal --default-toolchain none
PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
# Tried again for two minutes, as the other jobs do
# (.github/actions/rust-toolchain/action.yml says why): a release waits
# for this build too.
attempt=1
until rustup toolchain install stable --profile minimal --no-self-update; do
    [ "$attempt" -lt 5 ] || exit 1
    attempt=$((attempt + 1))
    echo "rustup toolchain install failed; trying again in 30 s." >&2
    sleep 30
done
rustup default stable
rustc --version --verbose

SDL3=$WORK/sdl3
if [ ! -e "$SDL3/lib/libSDL3.so.0" ]; then
    curl -fsSL --retry 7 --retry-all-errors -o "$WORK/sdl3.tar.gz" \
        "https://github.com/libsdl-org/SDL/releases/download/release-$SDL_VERSION/SDL3-$SDL_VERSION.tar.gz"
    tar xzf "$WORK/sdl3.tar.gz" -C "$WORK"
    cmake -S "$WORK/SDL3-$SDL_VERSION" -B "$WORK/sdl3-build" -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="$SDL3" -DCMAKE_INSTALL_LIBDIR=lib \
        -DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TEST_LIBRARY=OFF -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF
    cmake --build "$WORK/sdl3-build" --parallel
    cmake --install "$WORK/sdl3-build"
fi

# Rust links musl programs statically unless told otherwise: a static
# program can't load SDL's backends, and a static core can't be built.
DYNAMIC="-C target-feature=-crt-static"

# rust-dos-relay uses nothing of ALSA, which the library it is built from
# links. LLD leaves such a library out, where GNU ld still lists it and
# the relay wouldn't start without it. rustc takes LLD by itself only for
# glibc on x86-64. Unlike Ubuntu's, Alpine's compiler doesn't pass
# --as-needed, which counts only for the libraries after it: it has to
# come first, where rustc's `link-arg` can't put it. rustc tells from the
# name `cc` what kind of linker the script is.
mkdir -p "$WORK/linker"
printf '#!/bin/sh\nexec /usr/bin/cc -fuse-ld=lld -Wl,--as-needed "$@"\n' > "$WORK/linker/cc"
chmod +x "$WORK/linker/cc"
LINKER="-C linker=$WORK/linker/cc"

# The program finds SDL3 in lib/ beside it, as in the other tarballs.
export CARGO_TARGET_DIR="$WORK/target"
PKG_CONFIG_PATH="$SDL3/lib/pkgconfig" LIBRARY_PATH="$SDL3/lib" \
    RUSTFLAGS="$DYNAMIC $LINKER -C link-arg=-Wl,-rpath,\$ORIGIN/lib" \
    cargo build --release --locked

NAME=rust-dos-$VERSION-linux-$ARCH-musl
STAGE=$WORK/stage/rust-dos
rm -rf "$WORK/stage"
mkdir -p "$STAGE/lib"
cp "$CARGO_TARGET_DIR/release/rust-dos" "$CARGO_TARGET_DIR/release/rust-dos-relay" \
    README.md TUTORIALS.md REFERENCE.md CONFIGURATION.md LICENSE THIRD-PARTY-NOTICES "$STAGE/"
cp -L "$SDL3/lib/libSDL3.so.0" "$STAGE/lib/"
cp "$SDL3/share/licenses/SDL3/LICENSE.txt" "$STAGE/SDL3-LICENSE.txt"
strip "$STAGE/rust-dos" "$STAGE/rust-dos-relay" "$STAGE/lib/libSDL3.so.0"
tar czf "out/$NAME.tar.gz" -C "$WORK/stage" rust-dos

# A target directory of its own: the core's workspace has another lock
# file and release profile.
export CARGO_TARGET_DIR="$WORK/target-libretro"
(cd libretro && RUSTFLAGS="$DYNAMIC $LINKER" cargo build --release --locked)

NAME=rust-dos-$VERSION-libretro-linux-$ARCH-musl
STAGE=$WORK/$NAME
rm -rf "$STAGE" "out/$NAME.zip"
mkdir "$STAGE"
# The name frontends look for: without the lib prefix.
cp "$CARGO_TARGET_DIR/release/librust_dos_libretro.so" "$STAGE/rust_dos_libretro.so"
cp libretro/rust_dos_libretro.info libretro/README.md LICENSE THIRD-PARTY-NOTICES "$STAGE/"
(cd "$WORK" && zip -r -q "$SRC/out/$NAME.zip" "$NAME")
ls -l out
