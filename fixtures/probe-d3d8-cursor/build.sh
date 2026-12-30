#!/bin/sh
# Builds D3DCUR.EXE in this folder with MinGW's 32-bit compiler, the one
# the conformance tests use (or CC). No C runtime: Windows 98's MSVCRT.DLL
# lacks what MinGW's startup code needs.
set -e
CC=${CC:-i686-w64-mingw32-gcc-win32}
$CC -O1 -Wall -s -mwindows -nostdlib -Wl,-e,_start -o D3DCUR.EXE d3dcur.c \
    -luser32 -lgdi32 -lkernel32 -lgcc
ls -l D3DCUR.EXE
