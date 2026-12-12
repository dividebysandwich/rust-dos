#!/bin/sh
# Builds UPTIME.EXE, a Win32 program, and MSGTM16.EXE, a Win16 one,
# with Open Watcom, in this folder. WATCOM has the compiler's folder.
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
rm -f ./uptime.obj ./UPTIME.EXE ./msgtm16.obj ./MSGTM16.EXE
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")" \
    wcl386 -q -bt=nt -l=nt_win -fe=UPTIME.EXE uptime.c winmm.lib ole32.lib || exit 1
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -zW -fe=MSGTM16.EXE msgtm16.c || exit 1
# The object files hold the host's paths: none is left here.
rm -f ./uptime.obj ./msgtm16.obj
ls -l UPTIME.EXE MSGTM16.EXE
