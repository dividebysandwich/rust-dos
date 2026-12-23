#!/bin/sh
# Builds DIB16.EXE, COLOUR16.EXE and SCREEN16.EXE with Open Watcom: WATCOM is
# its folder, with wcl386 and wlink on PATH.
set -e
cd "$(dirname "$0")"
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt -fe=dib16.exe \
    dib16.c gdi32.lib user32.lib ddraw.lib
rm dib16.obj
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt -fe=colour16.exe \
    colour16.c gdi32.lib user32.lib ddraw.lib
rm colour16.obj
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win -fe=screen16.exe \
    screen16.c gdi32.lib user32.lib
rm screen16.obj
