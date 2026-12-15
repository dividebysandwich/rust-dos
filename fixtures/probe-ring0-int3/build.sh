#!/bin/sh
# Builds R0INT3.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./ring0int3.obj ./R0INT3.EXE
wcl386 -q -bt=nt -l=nt_win -fe=R0INT3.EXE ring0int3.c || exit 1
# The object file holds the host's paths: none is left here.
rm -f ./ring0int3.obj
ls -l R0INT3.EXE
