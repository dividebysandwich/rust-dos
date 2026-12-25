#!/bin/sh
# Builds pshclose.exe in the current folder with MinGW-w64's i686
# compiler (CC names another), without the C runtime. Its subsystem
# version is 4.0, which Windows 98 needs.
set -e
"${CC:-i686-w64-mingw32-gcc-win32}" -Os -Wall -Wno-unused-parameter \
    -ffreestanding -fno-stack-protector -mno-sse \
    -D_WIN32_IE=0x0400 -DWINVER=0x0400 \
    -nostdlib -mwindows -Wl,-e,_start -Wl,--subsystem,windows:4.0 -s \
    "$(dirname "$0")/pshclose.c" -o pshclose.exe \
    -lcomctl32 -luser32 -lkernel32
