#!/bin/sh
# Builds INETPRB.EXE and URLPRB.EXE in this folder with MinGW-w64's i686 compiler (the
# one CI's conformance tests use), without the C library, for Windows 95
# and 98 (OS and subsystem version 4.0). In WSL or Linux:
#   sh build.sh
# or from Windows: wsl -d Ubuntu -- sh build.sh
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o INETPRB.EXE inetprb.c -lkernel32 -luser32 -lwininet
i686-w64-mingw32-gcc-win32 -O1 -fno-builtin -nostdlib -mwindows -e _start \
    -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
    -Wl,--major-os-version,4,--minor-os-version,0 \
    -o URLPRB.EXE urlprb.c -lkernel32 -luser32 -lwininet
