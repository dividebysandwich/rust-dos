#!/bin/sh
# Builds both programs with MinGW-w64 (i686), whose MSVCRT is the system's.
set -e
cd "$(dirname "$0")"
i686-w64-mingw32-gcc -O1 -s -o MALLOCHD.EXE mallochd.c
i686-w64-mingw32-gcc -O1 -s -mwindows -o CARDFLAG.EXE cardflag.c
