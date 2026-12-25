#!/bin/sh
# Builds DIB16.EXE, COLOUR16.EXE, SCREEN16.EXE, DRAW16.EXE and the Win16
# BITS16.EXE with Open Watcom: WATCOM is its folder, with wcl, wcl386 and
# wlink on PATH.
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
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win -fe=draw16.exe \
    draw16.c gdi32.lib user32.lib winmm.lib ole32.lib oleaut32.lib uuid.lib
INCLUDE="$WATCOM\\h;$WATCOM\\h\\win" wcl -q -bt=windows -l=windows -ml \
    -fe=bits16.exe bits16.c
rm draw16.obj bits16.obj
