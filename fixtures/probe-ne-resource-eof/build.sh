#!/bin/sh
# Builds RESFULL.EXE with Open Watcom, in this folder, marks it for
# Windows 3.10, and makes RESLONG.EXE and RESCUT.EXE from it (cut.py).
# WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
python make_data.py || exit 1
rm -f ./resprb.obj ./resprb.res ./RESFULL.EXE ./RESLONG.EXE ./RESCUT.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=RESFULL.EXE resprb.c || exit 1
wrc -q -31 -bt=windows resprb.rc RESFULL.EXE || exit 1
python cut.py RESFULL.EXE || exit 1
ls -l RES*.EXE
