#!/bin/sh
# Builds rasoff.exe, rasmore.exe and rasrest.exe with MinGW-w64 (i686), next to the
# sources.
cd "$(dirname "$0")" || exit 1
for name in rasoff rasmore rasrest; do
  i686-w64-mingw32-gcc-win32 -std=gnu89 -w -O0 -fno-builtin \
    -nostdlib -Wl,-e,_start -mwindows -Wl,--disable-dynamicbase \
    -o $name.exe $name.c -lkernel32 -luser32 -lgcc || exit 1
done
