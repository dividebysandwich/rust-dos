#!/bin/sh
# Builds WAVRES16.EXE, the Win16 program, with Open Watcom, in this folder.
# build32.cmd builds the Win32 one.
# WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ml -zu -wx -k16384 -fe=wavres16.exe wavreset.c mmsystem.lib
# The object files hold the host's paths: none is left here.
rm -f ./*.obj ./*.res
ls -l ./*.exe
