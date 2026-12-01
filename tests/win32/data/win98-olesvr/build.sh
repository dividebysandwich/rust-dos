#!/bin/sh
# Builds OLEPRB.EXE, the OLE 1 probe, with Open Watcom, in this folder.
# WATCOM has the compiler's folder. oledde.c and oleprb2.h are the DDE
# probe's, in ../win98-dde: the compiler finds them through INCLUDE,
# after this folder's oleprb.h.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt");$(cygpath -w ../win98-dde)"
export WATCOM PATH INCLUDE
rm -f ./*.obj ./OLEPRB.EXE
wcl386 -bt=nt -zq -w3 -l=nt_win -fe=OLEPRB.EXE oleprb.c \
  user32.lib kernel32.lib gdi32.lib advapi32.lib || exit 1
ls -l OLEPRB.EXE
