#!/bin/sh
# Builds the probes with OpenWatcom (WATCOM set, its tools on PATH), and
# lmpe.exe with MinGW-w64.
cd "$(dirname "$0")" && export INCLUDE="$WATCOM/h;$WATCOM/h/win" &&
  wcl -q -ml -2 -bt=windows -l=windows -zW gdibits.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW gdifull.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW loadlib.c &&
  wcl -q -ml -2 -bt=windows -bd -zu -l=windows_dll -zW lmdll.c &&
  "${MINGW:-i686-w64-mingw32-gcc}" -s -O2 -mwindows -o lmpe.exe lmpe.c
