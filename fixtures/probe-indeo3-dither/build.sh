#!/bin/sh
# Builds IR32DITH.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./ir32dith.obj ./IR32DITH.EXE
wcl386 -q -bt=nt -l=nt -ox -fe=IR32DITH.EXE ir32dith.c winmm.lib || exit 1
# .gitignore doesn't cover the object file.
rm -f ./ir32dith.obj
ls -l IR32DITH.EXE
