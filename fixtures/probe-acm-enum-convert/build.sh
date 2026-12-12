#!/bin/sh
# Builds ACMCONV.EXE in this folder with MinGW's 32-bit compiler, the one
# the conformance tests use (i686-w64-mingw32-gcc-win32, or CC). No C
# runtime: Windows 98's MSVCRT.DLL lacks what MinGW's startup code needs.
set -e
CC=${CC:-i686-w64-mingw32-gcc-win32}
$CC -O1 -Wall -s -mwindows -nostdlib -Wl,-e,_start -o ACMCONV.EXE acmconv.c \
    -lmsacm32 -luser32 -lkernel32 -lgcc
ls -l ACMCONV.EXE
