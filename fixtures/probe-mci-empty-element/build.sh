#!/bin/sh
# Builds MCIEMPTY.EXE, MCINAMES.EXE and MCINAME6.EXE (16-bit) with Open
# Watcom, in this folder. WATCOM has the compiler's folder. Runs in Git
# Bash on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$ow/binnt:$PATH"
export WATCOM PATH
rm -f ./*.obj ./*.EXE
for name in mciempty mcinames; do
    [ -f $name.c ] || continue
    exe=$(echo $name | tr a-z A-Z).EXE
    INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/nt")" \
        wcl386 -q -bt=nt -l=nt_win "-fe=$exe" $name.c winmm.lib ole32.lib
done
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -ml -bt=windows -l=windows -fe=MCINAME6.EXE mciname6.c mmsystem.lib
# The object files hold the host's paths: none is left here.
rm -f ./*.obj
ls -l ./*.EXE
