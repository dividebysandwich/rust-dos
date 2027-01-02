#!/bin/sh
# Builds PATNEG.EXE (Win32) and PATNEG16.EXE (Win16) with Open Watcom
# (WATCOM set to it).
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
case "$(uname -s)" in
MINGW* | MSYS* | CYGWIN*)
    bin=$(cygpath -u "$WATCOM")
    export PATH="$bin/binnt64:$bin/binnt:$PATH"
    WATCOM=$(cygpath -m "$WATCOM") sep=';' ;;
*) export PATH="$WATCOM/binl64:$PATH" sep=':' ;;
esac
INCLUDE="$WATCOM/h$sep$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win \
    -fe=PATNEG.EXE patneg.c
INCLUDE="$WATCOM/h$sep$WATCOM/h/win" wcl -q -bt=windows -l=windows -ml \
    -fe=PATNEG16.EXE patneg.c
rm -f ./*.o ./*.obj ./*.err
