#!/bin/sh
# Builds gdibits.exe, loadlib.exe and lmdll.dll with OpenWatcom (WATCOM
# set, its tools on PATH).
cd "$(dirname "$0")" && export INCLUDE="$WATCOM/h;$WATCOM/h/win" &&
  wcl -q -ml -2 -bt=windows -l=windows -zW gdibits.c &&
  wcl -q -ml -2 -bt=windows -l=windows -zW loadlib.c &&
  wcl -q -ml -2 -bt=windows -bd -zu -l=windows_dll -zW lmdll.c
