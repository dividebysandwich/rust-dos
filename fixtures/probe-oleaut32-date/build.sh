#!/bin/sh
# Builds DATE32.EXE with MinGW-w64, in this folder.
"${CC:-i686-w64-mingw32-gcc}" -O1 -Wall -mwindows -o DATE32.EXE date32.c -loleaut32
