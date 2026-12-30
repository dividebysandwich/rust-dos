#!/bin/sh
# Builds CRTOLD.EXE with MinGW-w64 for i686, without a C runtime.
cd "$(dirname "$0")" || exit 1
i686-w64-mingw32-gcc-win32 -O1 -march=i486 -fno-builtin -fno-omit-frame-pointer \
  -fno-toplevel-reorder -mno-stack-arg-probe -nostdlib -s \
  -Wl,--subsystem,windows:4.0,-e,_start_ -o CRTOLD.EXE crtold.c \
  -lkernel32 -luser32
