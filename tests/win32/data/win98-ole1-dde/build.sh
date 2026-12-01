#!/bin/sh
# Builds OLEWIRE.EXE, the OLE 1 wire probe, with Open Watcom, in this
# folder. WATCOM has the compiler's folder. oletest.c, olecall.h and
# oleprb.h are the OLE 1 probe's, in ../win98-olesvr, and oledde.c and
# oleprb2.h the DDE probe's, in ../win98-dde: the compiler finds them
# through INCLUDE, in that order.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")"
INCLUDE="$INCLUDE;$(cygpath -w ../win98-olesvr);$(cygpath -w ../win98-dde)"
export WATCOM PATH INCLUDE
rm -f ./*.obj ./OLEWIRE.EXE
wcl386 -bt=nt -zq -w3 -l=nt_win -fe=OLEWIRE.EXE olewire.c \
  user32.lib kernel32.lib gdi32.lib advapi32.lib || exit 1
ls -l OLEWIRE.EXE
