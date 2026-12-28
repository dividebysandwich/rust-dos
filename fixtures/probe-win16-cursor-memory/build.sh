#!/bin/sh
# Builds CURBITS.EXE, CURCALL.EXE and CURSHOW.EXE, Win16 programs, with
# Open Watcom, in this folder. WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./*.obj ./CURBITS.EXE ./CURCALL.EXE ./CURSHOW.EXE
python mkcur.py
for name in curbits curcall curshow; do
    exe=$(echo "$name" | tr a-z A-Z).EXE
    INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
        wcl -q -bt=windows -l=windows -ms -wx -fe="$exe" "$name.c"
    # The object file holds the host's paths: none is left here.
    rm -f ./*.obj
    wrc -q -bt=windows -30 -i="$(cygpath -w "$ow/h/win")" curbits.rc "$exe"
done
rm -f test.cur curbits.res ./*.err
ls -l CURBITS.EXE CURCALL.EXE CURSHOW.EXE
