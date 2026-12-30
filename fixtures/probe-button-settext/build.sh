#!/bin/sh
# Builds BTNTEXT.EXE with MinGW-w64's i686 compiler, without the C
# library, for Windows 95 and 98 (OS and subsystem version 4.0). $1 is
# the output path (default: BTNTEXT.EXE in the current directory).
i686-w64-mingw32-gcc-win32 -O1 -Wall -fno-builtin -nostdlib -mwindows \
    -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o "${1:-BTNTEXT.EXE}" btntext.c -lkernel32 -luser32 -lgdi32
