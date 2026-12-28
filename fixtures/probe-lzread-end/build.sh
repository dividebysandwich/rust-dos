#!/bin/sh
# Build the Win16 probe with Open Watcom from Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
define=
case "${1:-eof}" in
    eof) source=lzeof.c; program=LZEOF.EXE ;;
    window) source=lzwindow.c; program=LZWIN.EXE ;;
    edge) source=lzedge.c; program=LZEDGE.EXE ;;
    counts) source=lzedge.c; program=LZCOUNT.EXE; define=-dPROBE_COUNTS ;;
    cold) source=lzedge.c; program=LZCOLD.EXE; define=-dPROBE_COLD ;;
    *) echo "usage: $0 [eof|window|edge|counts|cold]" >&2; exit 2 ;;
esac
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ms -wx ${define:+"$define"} \
        -fe="$program" "$source"
