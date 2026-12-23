#!/bin/sh
# Builds D3DRT.EXE (Direct3D 8) and D3D9RT.EXE (Direct3D 9) in this
# folder with MinGW's 32-bit compiler, the one the conformance tests use
# (or CC). No C runtime: Windows 98's MSVCRT.DLL lacks what MinGW's
# startup code needs. D3D8.DLL and D3D9.DLL are loaded at run time, so
# no import library is needed.
set -e
CC=${CC:-i686-w64-mingw32-gcc-win32}
$CC -O1 -Wall -s -mwindows -nostdlib -Wl,-e,_start -o D3DRT.EXE d3drt.c \
    -luser32 -lkernel32 -lgcc
$CC -O1 -Wall -s -mwindows -nostdlib -Wl,-e,_start -o D3D9RT.EXE d3d9rt.c \
    -luser32 -lkernel32 -lgcc
ls -l D3DRT.EXE D3D9RT.EXE
