#!/bin/sh
# Builds RECPROBE.EXE in this folder with MinGW, with no C library, so
# that it runs on Windows 98 SE as it is. CC is i686-w64-mingw32-gcc (or
# WSL's i686-w64-mingw32-gcc-win32).
cd "$(dirname "$0")" || exit 1
CC=${CC:-i686-w64-mingw32-gcc}
$CC -O1 -march=i486 -Wall -Wno-format -ffreestanding -fno-tree-loop-distribute-patterns \
    -s -nostdlib -Wl,-e,_start@0 recprobe.c -o RECPROBE.EXE \
    -lole32 -loleaut32 -luuid -luser32 -lkernel32 -lgcc || exit 1
ls -l RECPROBE.EXE
