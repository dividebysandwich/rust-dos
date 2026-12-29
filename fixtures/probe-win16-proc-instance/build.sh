#!/bin/sh
# Build the Win16 program and its private assembly callbacks.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
wasm -q procedures.asm
wcl -q -bt=windows -l=windows -mm -zu -zWs -wx -k8192 \
    -fe=PROCINST.EXE procinst.c procedures.obj
wasm -q dllprobe.asm
wcl -q -bd -bt=windows -l=windows_dll -mm -zu -wx -fe=CALLBACK.DLL callback.c dllprobe.obj
