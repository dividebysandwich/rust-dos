#!/bin/sh
# Builds CLOSEPAL.EXE, a 16-bit Windows program, with Open Watcom (WATCOM).
set -eu
cd "$(dirname "$0")"
ow=$(cygpath -u "${WATCOM:?Set WATCOM to the Open Watcom installation}")
WATCOM=$(cygpath -w "$ow") PATH="$ow/binnt64:$PATH"
export WATCOM PATH
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ms -wx -fe=CLOSEPAL.EXE closepal.c
rm -f ./*.obj
