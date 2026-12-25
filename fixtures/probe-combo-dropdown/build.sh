#!/bin/sh
# Builds COMBO.EXE with Open Watcom: WATCOM is its folder, with wcl386
# and wlink on PATH.
set -e
cd "$(dirname "$0")"
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win -fe=combo.exe combo.c
rm combo.obj
