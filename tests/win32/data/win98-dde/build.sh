#!/bin/sh
# Builds OLEPRB.EXE, the DDE probe, with Open Watcom, in this folder.
# WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
export WATCOM PATH INCLUDE
rm -f ./*.obj ./OLEPRB.EXE
wcl386 -bt=nt -zq -w3 -l=nt_win -fe=OLEPRB.EXE ddeprb.c \
  user32.lib kernel32.lib gdi32.lib advapi32.lib || exit 1
ls -l OLEPRB.EXE
