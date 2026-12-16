#!/bin/sh
# Build the Windows 98 probe with Open Watcom.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
wcl386 -q -bt=nt -l=nt_win -fe=DMSCAN.EXE dmscan.c ole32.lib
