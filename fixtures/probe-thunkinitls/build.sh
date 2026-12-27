#!/bin/sh
# Builds THUNKLS.EXE and DLLPATH.EXE with Open Watcom, in this folder.
# WATCOM has the compiler's folder. ThunkInitLS is KERNEL32's ordinal
# 43, which no import library has, so the build makes one with that
# import.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./thunkls.obj ./THUNKLS.EXE ./k32ord.lib ./dllpath.obj ./DLLPATH.EXE
wlib -q -n k32ord.lib "++_ThunkInitLS@20.KERNEL32..43" || exit 1
wcl386 -q -bt=nt -l=nt -ox -fe=THUNKLS.EXE thunkls.c k32ord.lib || exit 1
wcl386 -q -bt=nt -l=nt -ox -fe=DLLPATH.EXE dllpath.c || exit 1
# .gitignore doesn't cover these.
rm -f ./thunkls.obj ./k32ord.lib ./dllpath.obj
ls -l THUNKLS.EXE DLLPATH.EXE
