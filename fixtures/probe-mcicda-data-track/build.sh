#!/bin/sh
# Builds MCICD.EXE with MinGW-w64's i686 compiler, without the C
# runtime, so it needs only KERNEL32, USER32 and WINMM.
set -e
cd "$(dirname "$0")"
i686-w64-mingw32-gcc -O1 -s -mwindows -nostdlib -fno-builtin \
    -e _WinMainCRTStartup@0 -o MCICD.EXE mcicd.c -lwinmm -luser32 -lkernel32
ls -l MCICD.EXE
