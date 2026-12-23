#!/bin/sh
# Builds DSIZE.EXE with MinGW-w64's i686 compiler, without the C library,
# for Windows 95 (OS and subsystem version 4.0), and DSIZE16.EXE with Open
# Watcom, marked for Windows 3.10. WATCOM has Open Watcom's folder. In WSL
# or Linux: sh build.sh
set -e
cd "$(dirname "$0")"
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o DSIZE.EXE dsize.c -ladvapi32 -lkernel32 -luser32 -lgdi32
PATH="$WATCOM/binl64:$WATCOM/binl:$PATH"
INCLUDE="$WATCOM/h:$WATCOM/h/win"
export PATH INCLUDE
rm -f dsize16.o DSIZE16.EXE
wcl -q -2 -bt=windows -ml -zW -l=windows -fe=DSIZE16.EXE dsize16.c
wrc -q -31 -t DSIZE16.EXE
rm -f dsize16.o
