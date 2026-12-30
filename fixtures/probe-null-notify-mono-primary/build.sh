#!/bin/sh
# Builds NULLNTFY.EXE with MinGW-w64's i686 compiler, without the C
# runtime.
set -e
cd "$(dirname "$0")"
i686-w64-mingw32-gcc-win32 -O1 -s -mwindows -nostdlib -fno-builtin \
    -Wl,--major-subsystem-version,4 -Wl,--minor-subsystem-version,0 \
    -e _WinMainCRTStartup@0 -o NULLNTFY.EXE nullntfy.c \
    -ldsound -lwinmm -luser32 -lkernel32
ls -l NULLNTFY.EXE
