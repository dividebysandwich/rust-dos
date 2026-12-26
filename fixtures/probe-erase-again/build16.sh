#!/bin/sh
# Builds ERASE16.EXE. WATCOM names OpenWatcom's folder; its binnt64 (or
# binl64) is on PATH.
set -eu
cd "$(dirname "$0")"
INCLUDE="$WATCOM/h/win;$WATCOM/h" wcl -q -bt=windows -l=windows -zW -ml -fe=erase16.exe erase16.c
