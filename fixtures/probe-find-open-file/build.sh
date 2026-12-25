#!/bin/sh
# Builds FOPEN.EXE, a 16-bit DOS program, with Open Watcom. WATCOM is its
# folder (the one that holds binnt64 and h). Run in this folder.
set -e
: "${WATCOM:?set WATCOM to the folder of Open Watcom}"
export WATCOM INCLUDE="$WATCOM/h"
bin=$WATCOM
command -v cygpath >/dev/null && bin=$(cygpath -u "$WATCOM")
PATH="$bin/binnt64:$bin/binnt:$PATH"
wcl -q -bt=dos -ms -0 -k4096 -wx -fe=FOPEN.EXE fopen.c
rm -f fopen.o fopen.obj
