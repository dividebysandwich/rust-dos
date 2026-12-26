#!/bin/sh
# Builds DILOST.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt");$(cygpath -w "$ow/h/nt/directx")"
export WATCOM PATH INCLUDE
rm -f ./dilost.obj ./DILOST.EXE
wcl386 -q -bt=nt -l=nt_win -ox -fe=DILOST.EXE dilost.c dinput.lib dxguid.lib || exit 1
# .gitignore doesn't cover the object file.
rm -f ./dilost.obj
ls -l DILOST.EXE
