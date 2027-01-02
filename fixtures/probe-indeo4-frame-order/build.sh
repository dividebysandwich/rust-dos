#!/bin/sh
# Builds IV41ORD.EXE with MinGW-w64 (i686-w64-mingw32-gcc, or the compiler
# that CC names), in this folder.
"${CC:-i686-w64-mingw32-gcc}" -O2 -Wall -mwindows -o IV41ORD.EXE iv41ord.c \
    -lvfw32 -lversion -lgdi32
