#!/bin/sh
# Builds SYSINFO.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./sysinfo.obj ./SYSINFO.EXE
wcl386 -q -bt=nt -l=nt -ox -fe=SYSINFO.EXE sysinfo.c winmm.lib || exit 1
# .gitignore doesn't cover the object file.
rm -f ./sysinfo.obj
ls -l SYSINFO.EXE
