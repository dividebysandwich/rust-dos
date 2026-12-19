#!/bin/sh
# Builds BLT16.EXE and BLT32.EXE with Open Watcom (WATCOM set to it),
# and DEPTH8.EXE, DEPTH16.EXE and DEPTH32.EXE from
# fixtures/probe-gdi-upload's depth.c, which set the desktop's depth and
# start the probe as C:\CAL.EXE.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*)
    export PATH="$(cygpath -u "$WATCOM")/binnt64:$PATH"
    WATCOM=$(cygpath -m "$WATCOM") sep=';' ;;
*) export PATH="$WATCOM/binl64:$PATH" sep=':' ;;
esac
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wcl -q -bt=windows -l=windows -ms -wx -k16384 \
    -fe=BLT16.EXE blt.c mmsystem.lib
INCLUDE="$WATCOM/h$sep$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -wx -fe=BLT32.EXE blt.c \
    winmm.lib
for bits in 8 16 32; do
    INCLUDE="$WATCOM/h$sep$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -wx -dBITS=$bits \
        -fe=DEPTH$bits.EXE ../probe-gdi-upload/depth.c
done
rm -f ./*.o ./*.obj ./*.err
