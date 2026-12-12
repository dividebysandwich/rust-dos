#!/bin/sh
# Builds XOPTS.EXE in this folder with MinGW's 32-bit compiler and
# resource compiler, the ones the conformance tests use (or CC and
# WINDRES). No C runtime: Windows 98's MSVCRT.DLL lacks what MinGW's
# startup code needs. probe.x is the text file the resource holds.
set -e
CC=${CC:-i686-w64-mingw32-gcc-win32}
WINDRES=${WINDRES:-i686-w64-mingw32-windres}
$WINDRES -o xopts-res.o xopts.rc
$CC -O1 -Wall -s -mwindows -nostdlib -Wl,-e,_start -o XOPTS.EXE xopts.c xopts-res.o \
    -lole32 -lversion -ladvapi32 -luser32 -lkernel32 -lgcc
rm -f xopts-res.o
ls -l XOPTS.EXE
