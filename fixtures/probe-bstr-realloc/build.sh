#!/bin/sh
# Builds BSTR32.EXE with MinGW-w64 and BSTR16.EXE with OpenWatcom (wcl, with
# WATCOM set), in this folder.
"${CC:-i686-w64-mingw32-gcc}" -O1 -Wall -mwindows -o BSTR32.EXE bstr32.c -loleaut32 &&
    "${WIN16_CC:-wcl}" -zq -bt=windows -l=windows -ml -fe=BSTR16.EXE bstr16.c
