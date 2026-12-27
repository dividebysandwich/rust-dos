#!/bin/sh
# Builds IEVER.EXE in this folder with MinGW's 32-bit compiler, the one
# the conformance tests use (i686-w64-mingw32-gcc-win32, or CC). No C
# runtime: Windows 98's MSVCRT.DLL lacks what MinGW's startup code needs.
# Windows 95 and 98 need the subsystem and OS version 4.0.
set -e
CC=${CC:-i686-w64-mingw32-gcc-win32}
$CC -O1 -Wall -s -mwindows -nostdlib -Wl,-e,_start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o IEVER.EXE iever.c -ladvapi32 -lversion -luser32 -lkernel32 -lgcc
ls -l IEVER.EXE
