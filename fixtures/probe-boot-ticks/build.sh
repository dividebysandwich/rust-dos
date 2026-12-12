#!/bin/sh
# Builds UPTIME.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./uptime.obj ./UPTIME.EXE
wcl386 -q -bt=nt -l=nt_win -fe=UPTIME.EXE uptime.c winmm.lib || exit 1
# .gitignore doesn't cover the object file.
rm -f ./uptime.obj
ls -l UPTIME.EXE
