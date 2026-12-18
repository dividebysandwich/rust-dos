#!/bin/sh
# Builds EMFPRB.EXE in this folder with MinGW-w64's i686 compiler,
# without the C library, for Windows 95 and 98 (OS and subsystem
# version 4.0). In WSL or Linux:
#   sh build.sh
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRB.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32
