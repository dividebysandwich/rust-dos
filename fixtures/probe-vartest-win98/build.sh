#!/bin/sh
# Builds VARTEST.EXE, Wine 1.2.3's vartest.c with the conformance
# tests' framework and runtime, as tests/win32/conformance_tests.rs
# builds it, in this folder. CC is i686-w64-mingw32-gcc (or a wrapper
# for WSL's i686-w64-mingw32-gcc-win32). Run from the repository's root.
CC=${CC:-i686-w64-mingw32-gcc}
T=tests/conformance
F=fixtures/probe-vartest-win98
FLAGS="-O1 -march=i486 -w -D__USE_MINGW_ANSI_STDIO=0 -D__NO_CTYPE_INLINES"
printf '#define STANDALONE\n#include "wine/test.h"\nextern void func_vartest(void);\nconst struct test winetest_testlist[] = { { "vartest", func_vartest }, { 0, 0 } };\n' > $F/list.c
$CC $FLAGS -ffreestanding -fno-tree-loop-distribute-patterns -c $T/runtime/runtime.c -o $F/runtime.o || exit 1
$CC $FLAGS -I$T/wine/include -include $T/runtime/compat.h $T/wine/oleaut32/vartest.c \
    -nostdlib -Wl,-e,_mainCRTStartup $F/list.c $F/runtime.o \
    -lole32 -luser32 -lgdi32 -lkernel32 -ladvapi32 -loleaut32 -luuid -lgcc -o $F/VARTEST.EXE || exit 1
rm -f $F/list.c $F/runtime.o
ls -l $F/VARTEST.EXE
