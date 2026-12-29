#!/bin/sh
# Build the EXE-only and DLL-backed controls with Open Watcom.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
export INCLUDE="$WATCOM/h/win;$WATCOM/h"
mkdir -p exe dll
wcl -q -bt=windows -l=windows -zW -ml -fe=keyhook.exe keyhook.c
mv keyhook.exe exe/keyhook.exe
wcl -q -bt=windows -l=windows -zW -ml -dKEYHOOK_DLL -fe=keyhook.exe keyhook.c
mv keyhook.exe dll/keyhook.exe
wcl -q -bt=windows -bd -l=windows_dll -zW -zu -ml -fe=keydll.dll keydll.c
mv keydll.dll dll/keydll.dll
