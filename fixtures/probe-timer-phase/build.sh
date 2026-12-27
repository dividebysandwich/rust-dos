#!/bin/sh
# Builds PHASE16.EXE, a Win16 program, with Open Watcom, in this folder.
# WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./*.obj ./PHASE16.EXE
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ml -s -zu -fe=PHASE16.EXE phase.c mmsystem.lib
# The object file holds the host's paths: none is left here.
rm -f ./*.obj
ls -l PHASE16.EXE
