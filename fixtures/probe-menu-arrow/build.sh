#!/bin/sh
# Builds ODARROW.EXE, the Win16 program, with Open Watcom, in this folder.
# WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
wcl -q -bt=windows -l=windows -ml -zu -wx -k16384 -oe0 -fe=odarrow.exe odarrow.c
# The object files hold the host's paths: none is left here.
rm -f ./*.obj ./*.res ./*.bin
ls -l ./*.exe
