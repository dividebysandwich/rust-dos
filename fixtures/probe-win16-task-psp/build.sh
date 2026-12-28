#!/bin/sh
# WATCOM names Open Watcom's folder; its binnt64 (or binl64) must be on PATH.
set -eu
cd "$(dirname "$0")"
INCLUDE="$WATCOM/h/win;$WATCOM/h" wcl -q -bt=windows -l=windows -zW -ml -fe=tpspprb.exe tpspprb.c
INCLUDE="$WATCOM/h/win;$WATCOM/h" wcl -q -bt=windows -l=windows -zW -ml -fe=tpspchd.exe tpspchd.c
for n in tpsepar tpsechd tpsec40; do
    INCLUDE="$WATCOM/h/win;$WATCOM/h" wcl -q -bt=windows -l=windows -zW -ml -fe=$n.exe tpsepar.c
done
python mark40.py tpsec40.exe
