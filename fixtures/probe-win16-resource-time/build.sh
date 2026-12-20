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
# RES16 with the parts of a load timed at its end (RESP16), and the
# probe of the 7 ms step (STEP16), whose L10K is the RLE8.BMP that
# ../probe-gdi-upload/genbmp.py makes.
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wcl -q -bt=windows -l=windows -ms -wx -k16384 \
    -dPARTS -fe=RESP16.EXE res.c mmsystem.lib
wrc -q -bt=windows res16.res RESP16.EXE
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wcl -q -bt=windows -l=windows -ms -wx -k16384 \
    -fe=STEP16.EXE step.c mmsystem.lib
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wrc -q -bt=windows -r step.rc -fo=step16.res
wrc -q -bt=windows step16.res STEP16.EXE
INCLUDE="$WATCOM/h$sep$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -wx -dBITS=8 \
    -fe=DEPTH8.EXE ../probe-gdi-upload/depth.c
rm -f ./*.o ./*.obj ./*.err res16.res step16.res
