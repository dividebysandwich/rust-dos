#!/bin/sh
# Builds SAVE.EXE with Open Watcom: WATCOM is its folder, with wcl386
# and wlink on PATH.
set -e
cd "$(dirname "$0")"
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win -fe=save.exe save.c gdi32.lib user32.lib comdlg32.lib
rm save.obj
