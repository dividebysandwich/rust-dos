#!/bin/sh
# Builds DATE32.EXE with MinGW-w64 and DOTS16.EXE with OpenWatcom (wcl, with
# WATCOM set), in this folder.
"${CC:-i686-w64-mingw32-gcc}" -O1 -Wall -mwindows -o DATE32.EXE date32.c -loleaut32 &&
    "${WIN16_CC:-wcl}" -zq -bt=windows -l=windows -ml -fe=DOTS16.EXE dots16.c
