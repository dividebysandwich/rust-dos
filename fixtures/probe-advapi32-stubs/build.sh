#!/bin/sh
# Builds ADVSTB.EXE with Open Watcom: WATCOM is its folder, with wcl386
# and wlink on PATH.
set -e
cd "$(dirname "$0")"
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt -fe=advstb.exe \
    advstb.c gdi32.lib user32.lib
rm advstb.obj
