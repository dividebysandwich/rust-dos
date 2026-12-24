#!/bin/sh
# Builds the program and the DLLs with Open Watcom (WATCOM set to it).
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*)
    export PATH="$(cygpath -u "$WATCOM")/binnt64:$PATH"
    WATCOM=$(cygpath -m "$WATCOM") sep=';' ;;
*) export PATH="$WATCOM/binl64:$PATH" sep=':' ;;
esac
export WATCOM INCLUDE="$WATCOM/h/win$sep$WATCOM/h"
wcl -q -bt=windows -l=windows -zW -ml -fe=nresprb.exe nresprb.c
wcl -q -c -bt=windows -zW -zu -ml nresdll.c
wlink option quiet system windows_dll name nresdll.dll file nresdll.obj \
    option description "'names'" export NONRES.2
python cut.py nresdll.dll .
