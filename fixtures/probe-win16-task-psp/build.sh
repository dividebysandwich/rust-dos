#!/bin/sh
# WATCOM names Open Watcom's folder; its binnt64 (or binl64) must be on PATH.
set -eu
cd "$(dirname "$0")"
INCLUDE="$WATCOM/h/win;$WATCOM/h" wcl -q -bt=windows -l=windows -zW -ml -fe=tpspprb.exe tpspprb.c
INCLUDE="$WATCOM/h/win;$WATCOM/h" wcl -q -bt=windows -l=windows -zW -ml -fe=tpspchd.exe tpspchd.c
