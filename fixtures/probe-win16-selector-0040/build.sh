#!/bin/sh
# Builds SEL40.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./sel40.obj ./SEL40.EXE
wcl -q -2 -bt=windows -ml -zW -l=windows -fe=SEL40.EXE sel40.c || exit 1
wrc -q -31 -t SEL40.EXE || exit 1
ls -l SEL40.EXE
