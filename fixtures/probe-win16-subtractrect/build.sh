#!/bin/sh
# Builds RECT16.EXE and RECT32.EXE with Open Watcom: WATCOM is its
# folder, with wcl, wcl386 and wlink on PATH.
set -e
cd "$(dirname "$0")"
INCLUDE="$WATCOM\\h;$WATCOM\\h\\win" wcl -q -bt=windows -l=windows -zW -ms -fe=rect16.exe rect.c
rm rect.obj
INCLUDE="$WATCOM\\h;$WATCOM\\h\\nt" wcl386 -q -bt=nt -l=nt_win -fe=rect32.exe rect.c
rm rect.obj
