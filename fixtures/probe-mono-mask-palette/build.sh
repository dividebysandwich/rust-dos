#!/bin/sh
# Builds monobk.exe and ilmask.exe with OpenWatcom (WATCOM set, its tools
# on PATH).
cd "$(dirname "$0")" && INCLUDE="$WATCOM/h;$WATCOM/h/win" \
  wcl -q -ml -2 -bt=windows -l=windows -zW monobk.c &&
  INCLUDE="$WATCOM/h;$WATCOM/h/nt" \
  wcl386 -q -bt=nt -l=nt_win ilmask.c comctl32.lib gdi32.lib user32.lib
