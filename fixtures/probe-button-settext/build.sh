#!/bin/sh
# Builds the 32-bit probes with MinGW-w64's i686 compiler, without the C
# library: BTNTEXT.EXE and BTNCASES.EXE, for Windows 95 and 98 (OS and
# subsystem version 4.0), and the same programs marked as made for an
# older Windows, by their subsystem version: 3.10 for BTNTEXT3.EXE, and
# 3.0, 3.10 and 3.51 for BTNCAS30.EXE, BTNCAS31.EXE and BTNCAS35.EXE. Each
# writes C:\PRB\ and its name with .TXT, and BTNCASES.EXE and the like want
# BTNDLL31.DLL and BTNDLL40.DLL in C:\PRB too. $1 is the output folder
# (default: the current one).
set -e
out=${1:-.}
build() {
    i686-w64-mingw32-gcc-win32 -O1 -Wall -fno-builtin -nostdlib -mwindows \
        -e _start -DLOG="\"$1.TXT\"" \
        -Wl,--major-subsystem-version,"$3",--minor-subsystem-version,"$4" \
        -Wl,--major-os-version,4,--minor-os-version,0 \
        -o "$out/$1.EXE" "$2" -lkernel32 -luser32 -lgdi32
}
# A DLL that does nothing, for its instance.
library() {
    i686-w64-mingw32-gcc-win32 -O1 -Wall -nostdlib -shared -e _start@12 \
        -Wl,--major-subsystem-version,"$2",--minor-subsystem-version,"$3" \
        -Wl,--major-os-version,4,--minor-os-version,0 \
        -o "$out/$1.DLL" btndll.c
}
build BTNTEXT btntext.c 4 0
build BTNTEXT3 btntext.c 3 10
build BTNCASES btncases.c 4 0
build BTNCAS30 btncases.c 3 0
build BTNCAS31 btncases.c 3 10
build BTNCAS35 btncases.c 3 51
library BTNDLL31 3 10
library BTNDLL40 4 0
