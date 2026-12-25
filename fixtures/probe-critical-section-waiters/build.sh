#!/bin/sh
# Builds the six programs in this folder. CC is
# i686-w64-mingw32-gcc, or a wrapper for WSL's i686-w64-mingw32-gcc-win32.
CC=${CC:-i686-w64-mingw32-gcc}
cd "$(dirname "$0")" || exit 1
for name in critsec turns longest leavers resumer entries; do
    $CC -O1 -Wall -nostdlib -ffreestanding -e _start \
        -Wl,--subsystem,windows:4.0 \
        -o "$(echo $name | tr a-z A-Z).EXE" $name.c \
        -lkernel32 -luser32 || exit 1
done
