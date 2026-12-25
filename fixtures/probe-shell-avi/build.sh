#!/bin/sh
# Builds SHAVI.EXE in the current folder with Open Watcom, whose folder is
# in WATCOM and whose programs are on PATH.
here=$(dirname "$0")
INCLUDE="$WATCOM/h;$WATCOM/h/nt" exec wcl386 -q -bt=nt -l=nt_win \
    -fe=SHAVI.EXE "$here/shavi.c" comctl32.lib user32.lib
