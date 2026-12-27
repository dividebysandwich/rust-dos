#!/bin/sh
# Builds LIBWIN.EXE and LIBW.DLL, a Win16 program and its library, with Open
# Watcom, in this folder. WATCOM has the compiler's folder. Runs in Git Bash
# on Windows.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./*.obj
# Near data, so that several instances of the program can run, and -zWs, so
# that its procedures use the stack's data segment, whatever the window's
# instance is.
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=libwin.exe libwin.c
rm -f ./*.obj
dll() {
    name=$1
    shift
    wcl -q -bd -bt=windows -l=windows_dll -mm -zu -wx -fe="$name.dll" "$@"
    rm -f ./*.obj
}
dll libw libw.c
wlib -q -n -b imports.lib +libw.dll '++VIDEOFORWINDOWSVERSION.MSVIDEO.2'
dll libx -dIMPORTS libw.c imports.lib
dll libv -dVIDEO libw.c imports.lib
dll libf -dFAILS libw.c
wlib -q -n -b video.lib +libv.dll
dll liby -dIMPORTS -dBOTH libw.c imports.lib video.lib
rm -f video.lib
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 -fe=libst.exe libst.c \
    imports.lib
rm -f imports.lib
# The object files hold the host's paths: none is left here.
rm -f ./*.obj
ls -l ./*.exe ./*.dll
