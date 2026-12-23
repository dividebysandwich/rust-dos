#!/bin/sh
# Builds JPLAY.EXE with Open Watcom, in this folder, for Windows 3.10.
# WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./jplay.obj ./JPLAY.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=JPLAY.EXE jplay.c || exit 1
wrc -q -31 -bt=windows JPLAY.EXE || exit 1
