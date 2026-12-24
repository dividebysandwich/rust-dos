#!/bin/sh
# Builds CRITSEC.EXE in this folder. CC is i686-w64-mingw32-gcc, or a
# wrapper for WSL's i686-w64-mingw32-gcc-win32.
CC=${CC:-i686-w64-mingw32-gcc}
cd "$(dirname "$0")" || exit 1
$CC -O1 -Wall -nostdlib -ffreestanding -e _start \
    -Wl,--subsystem,windows:4.0 -o CRITSEC.EXE critsec.c \
    -lkernel32 -luser32
