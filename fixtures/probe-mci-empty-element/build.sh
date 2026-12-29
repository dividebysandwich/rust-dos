#!/bin/sh
# Builds MCIEMPTY.EXE with Open Watcom, in this folder. WATCOM has the
# compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./*.obj ./MCIEMPTY.EXE
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")" \
    wcl386 -q -bt=nt -l=nt_win -fe=MCIEMPTY.EXE mciempty.c winmm.lib
# The object file holds the host's paths: none is left here.
rm -f ./*.obj
ls -l MCIEMPTY.EXE
