#!/bin/sh
# Builds DDMODES.EXE with MinGW-w64's i686 compiler, without the C
# library, for Windows 95 and later (OS and subsystem version 4.0). In WSL
# or Linux: sh build.sh
set -e
cd "$(dirname "$0")"
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o DDMODES.EXE ddmodes.c -lkernel32 -luser32 -lgdi32
