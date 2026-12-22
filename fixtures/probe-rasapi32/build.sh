#!/bin/sh
# Builds rasoff.exe with MinGW-w64 (i686), next to the source.
cd "$(dirname "$0")" && i686-w64-mingw32-gcc-win32 -std=gnu89 -w -O0 -fno-builtin \
  -nostdlib -Wl,-e,_start -mwindows -Wl,--disable-dynamicbase \
  -o rasoff.exe rasoff.c -lkernel32 -luser32 -lgcc
