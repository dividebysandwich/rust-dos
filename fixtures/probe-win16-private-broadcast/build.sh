#!/bin/sh
# Builds WBCAST.EXE with Open Watcom, in this folder, then marks it for
# Windows 3.10, and builds W32RECV.EXE, its Win32 program. WATCOM has
# the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./wbcast.obj ./w32recv.obj ./WBCAST.EXE ./W32RECV.EXE
wcl -q -2 -bt=windows -ml -zW -l=windows -fe=WBCAST.EXE wbcast.c || exit 1
wrc -q -31 -t WBCAST.EXE || exit 1
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
wcl386 -q -bt=nt -l=nt_win -fe=W32RECV.EXE w32recv.c || exit 1
# The object files hold this folder's path on the host.
rm -f ./wbcast.obj ./w32recv.obj
ls -l WBCAST.EXE W32RECV.EXE
