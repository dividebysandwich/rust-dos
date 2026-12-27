#!/bin/sh
# Builds the 16-bit programs and the DLLs with Open Watcom (WATCOM set to it).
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
wcl -q -bt=windows -l=windows -zW -ml -fe=nresprb.exe nresprb.c shell.lib
wcl -q -c -bt=windows -zW -zu -ml nresdll.c
wlink option quiet system windows_dll name nresdll.dll file nresdll.obj \
    option description "'names'" export NONRES.2, RESIDENT.3 resident
python icon.py nresimp.ico
wrc -q -r -bt=windows nresimp.rc
wrc -q nresimp.res nresdll.dll
wcl -q -c -bt=windows -zW -ml -fo=impord.obj nresimp.c
wlink option quiet system windows name impord.exe file impord.obj \
    import NONRES NRESDLL.2
wrc -q nresimp.res impord.exe
wcl -q -c -bt=windows -zW -ml -dBYNAME -fo=impname.obj nresimp.c
wlink option quiet system windows name impname.exe file impname.obj \
    import NONRES NRESDLL.NONRES
wcl -q -c -bt=windows -zW -zu -ml nresnew.c
wlink option quiet system windows_dll name nresnew.dll file nresnew.obj \
    export DLLENTRYPOINT.3
wlink option quiet system windows_dll name nresres.dll file nresnew.obj \
    export DLLENTRYPOINT.3 resident
python typelib.py nresnew.tlb
wrc -q -r -bt=windows nresnew.rc
wrc -q nresnew.res nresnew.dll
python cut.py .
