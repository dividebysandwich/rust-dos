#!/bin/sh
# Builds CREATING.EXE and HANG.EXE, Win16 programs, with Open Watcom, in
# this folder. WATCOM has the compiler's folder. Runs in Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export INCLUDE
for p in creating hang; do
    rm -f ./*.obj
    option=
    [ $p = hang ] && option=-dHANG
    wcl -q -bt=windows -l=windows -ml -zu -wx -k16384 $option -fe=$p.exe creating.c
done
# The object files hold the host's paths: none is left here.
rm -f ./*.obj
ls -l ./*.exe
