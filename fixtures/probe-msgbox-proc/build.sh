#!/bin/sh
# Builds MBPROC.EXE and MBCMD16.EXE, Win16 programs, and MBCMD32.EXE, a
# Win32 one, with Open Watcom, in this folder. WATCOM has the
# compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./*.obj ./MBPROC.EXE ./MBCMD16.EXE ./MBCMD32.EXE
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -zW -fe=MBPROC.EXE mbproc.c || exit 1
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -zW -fe=MBCMD16.EXE mbcmd16.c || exit 1
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")" \
    wcl386 -q -bt=nt -l=nt_win -fe=MBCMD32.EXE mbcmd32.c || exit 1
# The object files hold the host's paths: none is left here.
rm -f ./*.obj
ls -l MBPROC.EXE MBCMD16.EXE MBCMD32.EXE
