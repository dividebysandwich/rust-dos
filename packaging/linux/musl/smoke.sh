#!/bin/sh
# Checks that the musl packages in out/ (build.sh) run on a system that
# has only what the release notes say they need. It runs as root in a
# fresh Alpine container, not the one that built them:
#
#   docker run --rm -v "$PWD:/src:ro" -w /src alpine:3.22 \
#     sh packaging/linux/musl/smoke.sh
#
# The programs' libraries, a DOS program run by `rust-dos run` and by the
# whole program on the dynamic recompiler, and the libretro core loaded
# and run by a frontend of stubs (load_core.py).
set -eu

HERE=$(dirname "$(readlink -f "$0")")
OUT=$PWD/out
ARCH=$(uname -m)

fail() {
    echo "smoke: $*" >&2
    exit 1
}

# The one file that $1 matches. A folder built in twice, under two
# versions, has more, and the check can't tell which to take.
package() {
    # Unquoted, so that the shell expands the pattern, and without IFS,
    # which would split it at the spaces a path can have.
    IFS=
    set -- $1
    unset IFS
    [ $# = 1 ] && [ -f "$1" ] || fail "expected one package, found: $*"
    echo "$1"
}

TARBALL=$(package "$OUT/rust-dos-*-linux-$ARCH-musl.tar.gz")
CORE_ZIP=$(package "$OUT/rust-dos-*-libretro-linux-$ARCH-musl.zip")
cd "$(mktemp -d)"

# musl's ldd exits with an error for a library or a symbol it can't find.
needs() {
    echo "$1 needs:"
    ldd "$1" || fail "$1 can't be loaded"
}

apk add --no-cache libgcc
tar xzf "$TARBALL"
# The relay runs on servers without a display or sound.
needs rust-dos/rust-dos-relay
rust-dos/rust-dos-relay --help > /dev/null

apk add --no-cache alsa-lib
needs rust-dos/rust-dos
ldd rust-dos/rust-dos | grep -q "libSDL3.so.0 => .*rust-dos/lib/" || fail "not the package's SDL3"
rust-dos/rust-dos --version

# HELLO.COM adds 1 to AX 65,536 times over, then prints "Hello DOS" and
# exits with code 3:
#   MOV CX,0 / XOR AX,AX / INC AX / LOOP $-1 / OR AX,AX / JNZ exit
#   MOV AH,9 / MOV DX,0118h / INT 21h / exit: MOV AX,4C03h / INT 21h
mkdir c
printf '\271\000\000\061\300\100\342\375\011\300\165\007' > c/HELLO.COM
printf '\264\011\272\030\001\315\041\270\003\114\315\041' >> c/HELLO.COM
printf 'Hello DOS\r\n$' >> c/HELLO.COM

code=0
rust-dos/rust-dos run -d c HELLO > run.txt < /dev/null || code=$?
[ "$code" = 3 ] || fail "rust-dos run exited with $code"
grep -q '^Hello DOS' run.txt || fail "rust-dos run printed: $(cat run.txt)"

# The window (SDL's dummy driver), the configuration and the recompiler.
# Where the recompiler gets no executable memory, the interpreter runs the
# program to the same end, so the list of translated blocks that
# RUST_DOS_PERF_MAP asks for shows that the recompiler did.
printf '[autoexec]\nHELLO > OUT.TXT\nEXIT\n' > smoke.conf
rm -f /tmp/perf-*.map
SDL_VIDEO_DRIVER=dummy RUST_DOS_PERF_MAP=1 timeout 120 rust-dos/rust-dos --config smoke.conf -d c \
    --core dynamic --deterministic --unpaced --audio-output null --log rust-dos.log ||
    { cat rust-dos.log; fail "rust-dos exited with an error"; }
grep -q '^Hello DOS' c/OUT.TXT || { cat rust-dos.log; fail "HELLO didn't run"; }
cat /tmp/perf-*.map 2> /dev/null | grep -q block_ || fail "the recompiler translated nothing"

apk add --no-cache python3 > /dev/null
unzip -q "$CORE_ZIP"
CORE=$(echo rust-dos-*-musl/rust_dos_libretro.so)
needs "$CORE"
if ldd "$CORE" | grep -Ei 'sdl|asound'; then
    fail "the core links SDL or ALSA"
fi
# The core's screen changes with a program that hangs too, so the batch
# file leaves HELLO's output in a file.
mkdir core
cp c/HELLO.COM core/
printf 'HELLO > OUT.TXT\r\n' > core/GO.BAT
python3 -I "$HERE/load_core.py" "$CORE" core/GO.BAT
grep -q '^Hello DOS' core/OUT.TXT || fail "HELLO didn't run in the core"
echo "smoke: passed"
