#!/bin/sh
# Builds the probes with OpenWatcom (WATCOM set, its tools on PATH), and
# lmpe.exe with MinGW-w64.
cd "$(dirname "$0")" && export INCLUDE="$WATCOM/h;$WATCOM/h/win" &&
  wcl -q -ml -2 -bt=windows -l=windows -zW gdibits.c toolhelp.lib &&
  wcl -q -ml -2 -bt=windows -l=windows -zW gdifull.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW loadlib.c &&
  wcl -q -ml -2 -bt=windows -bd -zu -l=windows_dll -zW lmdll.c &&
  WCL='-"option modname=LMMOD"' \
    wcl -q -ml -2 -bt=windows -bd -zu -l=windows_dll -zW -fe=lmfile.dll lmdll.c &&
  "${MINGW:-i686-w64-mingw32-gcc}" -s -O2 -mwindows -o lmpe.exe lmpe.c &&
  "${MINGW:-i686-w64-mingw32-gcc}" -s -O2 -mwindows -o gdi32.exe gdi32.c
