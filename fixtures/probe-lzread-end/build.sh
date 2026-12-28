#!/bin/sh
# Build the Win16 probe with Open Watcom from Git Bash on Windows.
set -eu
cd "$(dirname "$0")"
case "${1:-eof}" in
    eof) source=lzeof.c; program=LZEOF.EXE ;;
    window) source=lzwindow.c; program=LZWIN.EXE ;;
    edge) source=lzedge.c; program=LZEDGE.EXE ;;
    *) echo "usage: $0 [eof|window|edge]" >&2; exit 2 ;;
esac
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
export WATCOM PATH
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")" \
    wcl -q -bt=windows -l=windows -ms -wx -fe="$program" "$source"
