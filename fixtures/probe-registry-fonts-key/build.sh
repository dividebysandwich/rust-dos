#!/bin/sh
# Builds FNTREG.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./probe.obj ./FNTREG.EXE
wcl386 -q -bt=nt -l=nt_win -fe=FNTREG.EXE probe.c || exit 1
rm -f ./probe.obj
ls -l FNTREG.EXE
