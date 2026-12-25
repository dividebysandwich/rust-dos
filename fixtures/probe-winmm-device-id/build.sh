#!/bin/sh
# Builds MAPPER16.EXE, a Win16 program, with Open Watcom, in this
# folder. WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./*.obj ./MAPPER16.EXE
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ms -wx -zW -fe=MAPPER16.EXE mapper16.c mmsystem.lib
# The object file holds the host's paths: none is left here.
rm -f ./*.obj
ls -l MAPPER16.EXE
