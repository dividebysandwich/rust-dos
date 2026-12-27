#!/bin/sh
# Builds POLYFILL.EXE, CURVES.EXE and SLICES.EXE with Open Watcom: WATCOM
# is its folder, with wcl386 and wlink on PATH.
set -e
cd "$(dirname "$0")"
for n in polyfill curves slices; do
    INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win -fe=$n.exe $n.c
    rm $n.obj
done
