#!/bin/sh
# Builds WINMM.DLL (ours), PLAIN.EXE and LINKED.EXE with MinGW-w64's i686
# compiler, without the C runtime.
set -e
cd "$(dirname "$0")"
CC="i686-w64-mingw32-gcc-win32 -O1 -s -nostdlib -fno-builtin
    -Wl,--major-subsystem-version,4 -Wl,--minor-subsystem-version,0"
$CC -shared -Wl,--kill-at -e _DllMainCRTStartup@12 -o WINMM.DLL ownwinmm.c -lkernel32
$CC -mwindows -e _WinMainCRTStartup@0 -o PLAIN.EXE dllprb.c -luser32 -ladvapi32 -lkernel32
$CC -mwindows -DLINKED -e _WinMainCRTStartup@0 -o LINKED.EXE dllprb.c -lwinmm -luser32 -lkernel32
ls -l WINMM.DLL PLAIN.EXE LINKED.EXE
