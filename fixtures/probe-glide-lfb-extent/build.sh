#!/bin/sh
# Builds the probe with MinGW-w64 (i686).
set -e
cd "$(dirname "$0")"
i686-w64-mingw32-gcc -O1 -s -mwindows -Wall -o GLVIEW.EXE glview.c
