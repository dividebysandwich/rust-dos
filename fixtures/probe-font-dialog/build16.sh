#!/bin/sh
# Builds FONTDL16.EXE, a Win16 program, with Open Watcom, in this
# folder. WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./*.obj ./FONTDL16.EXE
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ml -wx -fe=FONTDL16.EXE fontdlg.c commdlg.lib
# The object file holds the host's paths: none is left here.
rm -f ./*.obj
ls -l FONTDL16.EXE
