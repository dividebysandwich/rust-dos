#!/bin/sh
# Builds RES16.EXE with Open Watcom (WATCOM set to it), with genres.py's
# pictures as its resources, and DEPTH8.EXE from
# fixtures/probe-gdi-upload's depth.c, which sets the desktop to 8 bits
# and starts the probe as C:\CAL.EXE.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*)
    export PATH="$(cygpath -u "$WATCOM")/binnt64:$PATH"
    WATCOM=$(cygpath -m "$WATCOM") sep=';' ;;
*) export PATH="$WATCOM/binl64:$PATH" sep=':' ;;
esac
python3 genres.py 2>/dev/null || python genres.py
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wcl -q -bt=windows -l=windows -ms -wx -k16384 \
    -fe=RES16.EXE res.c mmsystem.lib
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wrc -q -bt=windows -r res.rc -fo=res16.res
wrc -q -bt=windows res16.res RES16.EXE
INCLUDE="$WATCOM/h$sep$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -wx -dBITS=8 \
    -fe=DEPTH8.EXE ../probe-gdi-upload/depth.c
rm -f ./*.o ./*.obj ./*.err res16.res
