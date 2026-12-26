#!/bin/sh
# Builds W16EXEC.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./w16exec.obj ./W16EXEC.EXE
wcl -q -bt=windows -ml -zW -l=windows -fe=W16EXEC.EXE w16exec.c || exit 1
wrc -q -31 -t W16EXEC.EXE || exit 1
ls -l W16EXEC.EXE
