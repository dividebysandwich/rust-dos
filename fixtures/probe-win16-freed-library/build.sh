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
wcl -q -bd -bt=windows -l=windows_dll -mm -zu -wx -fe=libw.dll libw.c
# The object files hold the host's paths: none is left here.
rm -f ./*.obj
ls -l ./*.exe ./*.dll
