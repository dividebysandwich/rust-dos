#!/bin/sh
# Builds SYSLOCK.EXE and SYSCALLS.EXE in this folder with MinGW-w64.
set -e
CC=${CC:-i686-w64-mingw32-gcc-win32}
$CC -O1 -mwindows -o SYSLOCK.EXE syslock.c -lddraw -ldxguid -lgdi32 -lwinmm
$CC -O1 -mwindows -o SYSCALLS.EXE syscalls.c -lddraw -ldsound -ldxguid \
    -lgdi32 -lwinmm
