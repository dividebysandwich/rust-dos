#!/bin/sh
# Builds WRAPPRB.EXE in this folder with MinGW-w64's i686 compiler
# (Ubuntu 22.04's gcc-mingw-w64-i686-win32, as the conformance tests use),
# without the C runtime, for subsystem version 4.0, which Windows 98 needs.
i686-w64-mingw32-gcc-win32 -O1 -nostdlib -ffreestanding -fno-stack-protector \
    -e _start -mwindows -Wl,--subsystem,windows:4.0 -Wl,--major-os-version,4 \
    -o wrapprb.exe win98-richedit-wrap.c -lkernel32 -luser32
