#!/bin/sh
# Builds DCHANGE.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt");$(cygpath -w "$ow/h/nt/directx")"
export WATCOM PATH INCLUDE
rm -f ./dchange.obj ./DCHANGE.EXE
wcl386 -q -bt=nt -l=nt -ox -fe=DCHANGE.EXE dchange.c ddraw.lib || exit 1
# The object file holds this folder's path on the host.
rm -f ./dchange.obj
ls -l DCHANGE.EXE
