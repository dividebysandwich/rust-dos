#!/bin/sh
# Builds the probes with Open Watcom: gdb.c for Win16 and Win32, full.c
# for Win32, and probe-gdi-upload's depth.c as DEPTH8.EXE to
# DEPTH32.EXE, which set the desktop's depth before the probe runs.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
export PATH="$WATCOM/binl64:$PATH"

win16() {
    INCLUDE="$WATCOM/h:$WATCOM/h/win" wcl -q -bt=windows -l=windows -ms -wx -k16384 "$@"
}
win32() {
    INCLUDE="$WATCOM/h:$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -wx "$@"
}

win16 -fe=GDB16.EXE gdb.c
win32 -fe=GDB32.EXE gdb.c
win32 -fe=FULL.EXE full.c
for bits in 8 16 24 32; do
    win32 -dBITS=$bits -fe=DEPTH$bits.EXE ../probe-gdi-upload/depth.c
done
rm -f ./*.o ./*.obj ./*.err
