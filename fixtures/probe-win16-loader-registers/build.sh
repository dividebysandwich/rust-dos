#!/bin/sh
# Builds ENTRYREG.EXE with Open Watcom, WATCOM having its folder, and
# SELFD.DLL with fasm (on PATH) from ../probe-win16-self-loading.
set -e
cd "$(dirname "$0")"
ow=$(cygpath -u "$WATCOM"); WATCOM=$(cygpath -w "$ow"); PATH="$ow/binnt64:$ow/binnt:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"; export WATCOM PATH INCLUDE
rm -f entryreg.obj ENTRYREG.EXE
wcc -q -3 -bt=windows -ml -zW entryreg.c
wlink option quiet system windows name ENTRYREG.EXE file entryreg \
    library toolhelp
wrc -q -31 -t ENTRYREG.EXE
rm -f entryreg.obj
s=../probe-win16-self-loading
fasm $s/loader.asm loader.bin
fasm $s/libcode.asm libcode.bin
python $s/mkself.py loader.bin libcode.bin SELFD 22 SELFD.DLL library
rm -f loader.bin libcode.bin
