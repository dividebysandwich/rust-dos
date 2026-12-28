#!/bin/sh
# Builds OLESVR16.EXE in this folder with Open Watcom, WATCOM having its
# folder. It is marked for Windows 3.10.
set -e
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
wcl -q -2 -bt=windows -ml -zW -zu -l=windows -fe=OLESVR16.EXE olesvr.c \
    olesvr.lib shell.lib
wrc -q -31 -t OLESVR16.EXE
rm -f olesvr.obj
ls -l OLESVR16.EXE
