#!/bin/sh
# Builds SRDRAW.EXE with Open Watcom, in this folder, for Windows 3.10.
# WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./srdraw.obj ./SRDRAW.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=SRDRAW.EXE srdraw.c || exit 1
wrc -q -31 -bt=windows SRDRAW.EXE || exit 1
