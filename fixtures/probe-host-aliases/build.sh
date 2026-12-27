#!/bin/sh
# Builds ALIAS.EXE, COMMAPRB.EXE and HELLO.EXE in this folder. CC is i686-w64-mingw32-gcc (or
# i686-w64-mingw32-gcc-win32 in WSL's Ubuntu). Run from the repository's
# root.
CC=${CC:-i686-w64-mingw32-gcc}
F=fixtures/probe-host-aliases
$CC -O1 -s -mwindows -nostdlib -Wl,-e,_start -o $F/ALIAS.EXE $F/alias.c \
    -luser32 -lkernel32 -lgcc || exit 1
for p in commaprb:COMMAPRB hello:HELLO; do
    $CC -O1 -s -nostdlib -Wl,-e,_start -o $F/${p#*:}.EXE $F/${p%:*}.c \
        -luser32 -lkernel32 -lgcc || exit 1
done
ls -l $F/*.EXE
