#!/bin/sh
# Builds GABLOCK.EXE and QTFILM.EXE with MinGW-w64 for i686, whose C
# runtime is Windows 98's MSVCRT.DLL. PAD=0x2FC build.sh gives QTFILM the
# block of so many bytes that it puts in front of the film's.
cd "$(dirname "$0")" || exit 1
for p in gablock qtfilm; do
  i686-w64-mingw32-gcc -O1 -march=i486 -DPAD="${PAD:-0}" -s \
    -Wl,--subsystem,windows:4.0 \
    -o "$(echo $p | tr a-z A-Z).EXE" $p.c -lgdi32 || exit 1
done
