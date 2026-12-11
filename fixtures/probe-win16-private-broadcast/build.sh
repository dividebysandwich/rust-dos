#!/bin/sh
# Builds WBCAST.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./wbcast.obj ./WBCAST.EXE
wcl -q -2 -bt=windows -ml -zW -l=windows -fe=WBCAST.EXE wbcast.c || exit 1
wrc -q -31 -t WBCAST.EXE || exit 1
# The object file holds this folder's path on the host.
rm -f ./wbcast.obj
ls -l WBCAST.EXE
