#!/bin/sh
# Builds NANNORM.EXE with MinGW-w64 (i686-w64-mingw32-gcc, or the compiler
# that CC names), in this folder.
"${CC:-i686-w64-mingw32-gcc}" -O1 -Wall -mwindows -o NANNORM.EXE nannorm.c \
    -lddraw -ldxguid -lm
