#!/bin/sh
# Builds PROBE.EXE with MinGW-w64's i686 compiler (the one CI's
# conformance tests use), without the C library, for Windows 95 and 98
# (OS and subsystem version 4.0). Pass an output path as $1 if desired
# (default: PROBE.EXE in the current directory).
OUT="${1:-PROBE.EXE}"
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o "$OUT" probe.c -lkernel32 -luser32 -lgdi32
