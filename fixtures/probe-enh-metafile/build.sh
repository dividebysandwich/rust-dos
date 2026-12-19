#!/bin/sh
# Builds EMFPRB.EXE in this folder with MinGW-w64's i686 compiler,
# without the C library, for Windows 95 and 98 (OS and subsystem
# version 4.0). In WSL or Linux:
#   sh build.sh
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRB.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPLAY.EXE, the player of a folder of metafiles (README, "Skipper &
# Skito's own pages"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPLAY.EXE emfplay.c -lkernel32 -luser32 -lgdi32
# EMF16.EXE, the limits of 16 bits and a palette in the background:
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMF16.EXE emf16.c -lkernel32 -luser32 -lgdi32
# EMFPRBP.EXE, the printer's cases alone (README, "The printer"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DPRINTER_ONLY \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBP.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBD.EXE, the cases at the desktop's other depths alone:
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DDEPTH_ONLY \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBD.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
# EMFPRBK.EXE, `kept_more` alone (README, "EMFPRBK.EXE"):
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -DKEPT_ONLY \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o EMFPRBK.EXE emfprb.c -lkernel32 -luser32 -lgdi32 -loleaut32 -lwinspool
