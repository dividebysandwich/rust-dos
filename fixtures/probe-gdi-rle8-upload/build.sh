#!/bin/sh
set -eu

cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
export PATH="$WATCOM/binl64:$PATH"
export INCLUDE="$WATCOM/h:$WATCOM/h/win"
wcl -q -bt=windows -l=windows -ms -wx -fe=BLIT.EXE upload.c mmsystem.lib
wcl -q -bt=windows -l=windows -ms -wx -dSPARSE -fe=SPARSE.EXE upload.c mmsystem.lib

export INCLUDE="$WATCOM/h:$WATCOM/h/nt"
wcl386 -q -bt=nt -l=nt_win -wx -fe=DEPTH8.EXE depth8.c
wcl386 -q -bt=nt -l=nt_win -wx -fe=BLIT32.EXE upload.c winmm.lib
