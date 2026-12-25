#!/bin/sh
# Builds RCHARS.EXE in the current folder with Open Watcom: WATCOM is its
# folder, with wcl386 and wlink on PATH.
here=$(dirname "$0")
INCLUDE="$WATCOM/h;$WATCOM/h/nt" exec wcl386 -q -bt=nt -l=nt -fe=RCHARS.EXE \
    "$here/rchars.c" gdi32.lib user32.lib
