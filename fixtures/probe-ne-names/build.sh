#!/bin/sh
# WATCOM names OpenWatcom's folder; its binnt64 (or binl64) is on PATH.
set -eu
cd "$(dirname "$0")"
export INCLUDE="$WATCOM/h/win;$WATCOM/h"
wcl -q -bt=windows -l=windows -zW -ml -fe=nresprb.exe nresprb.c
wcl -q -c -bt=windows -zW -zu -ml nresdll.c
wlink option quiet system windows_dll name nresdll.dll file nresdll.obj \
    option description "'names'" export NONRES.2
python cut.py nresdll.dll .
