#!/bin/sh
# Builds BARMENU.EXE and BARMORE.EXE with Open Watcom: WATCOM is its
# folder, with wcl386 and wlink on PATH.
set -e
cd "$(dirname "$0")"
for name in barmenu barmore; do
    INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win \
        -fe=$name.exe $name.c gdi32.lib user32.lib
    rm $name.obj
done
