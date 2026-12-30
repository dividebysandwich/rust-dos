#!/bin/sh
# Builds BTNTEXT.EXE with MinGW-w64's i686 compiler, without the C
# library, for Windows 95 and 98 (OS and subsystem version 4.0), and
# BTNTEXT3.EXE, the same program marked as made for Windows 3.10, whose
# log is C:\PRB\BTNTEXT3.TXT. $1 is the output folder (default: the
# current one).
build() {
    i686-w64-mingw32-gcc-win32 -O1 -Wall -fno-builtin -nostdlib -mwindows \
        -e _start -DLOG="\"$4\"" \
        -Wl,--major-subsystem-version,"$2",--minor-subsystem-version,"$3" \
        -Wl,--major-os-version,4,--minor-os-version,0 \
        -o "$1" btntext.c -lkernel32 -luser32 -lgdi32
}
out=${1:-.}
build "$out/BTNTEXT.EXE" 4 0 BTNTEXT.TXT &&
build "$out/BTNTEXT3.EXE" 3 10 BTNTEXT3.TXT
