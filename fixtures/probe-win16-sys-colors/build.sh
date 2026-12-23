#!/bin/sh
# Builds syscolor.exe, sysset.exe and sysget.exe with OpenWatcom (WATCOM set,
# its tools on PATH), and sys32.exe with MinGW-w64.
cd "$(dirname "$0")" && export INCLUDE="$WATCOM/h;$WATCOM/h/win" &&
  wcl -q -ml -2 -bt=windows -l=windows -zW syscolor.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW sysset.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW sysget.c &&
  "${MINGW:-i686-w64-mingw32-gcc}" -s -O2 -mwindows -o sys32.exe sys32.c
