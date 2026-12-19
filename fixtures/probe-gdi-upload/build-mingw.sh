#!/bin/sh
# Builds GAPST32.EXE (gaps.c's MORE_TABLES), GAPSW32.EXE (its
# SPLIT_TABLES), INVM32.EXE (inv.c's MORE), GAPSE32.EXE (gaps.c's
# MORE_ERRORS), ONEM32.EXE and ONEMT32.EXE (its ONE_MORE and ONE_TALL)
# and DEPTH8.EXE to DEPTH32.EXE with MinGW-w64's i686 compiler, the one
# CI's conformance tests use, where Open Watcom isn't at hand. They link
# MSVCRT.DLL's functions but not its startup code, which Windows 98's
# lacks (start.c). In WSL or Linux: sh build-mingw.sh
set -eu
cd "$(dirname "$0")"
CC=${CC:-i686-w64-mingw32-gcc}
build() {
    out=$1
    shift
    $CC -O1 -Wall -s -mwindows -nostdlib -D__USE_MINGW_ANSI_STDIO=0 -Wl,-e,_start \
        -Wl,--major-subsystem-version,4,--minor-subsystem-version,0 \
        -Wl,--major-os-version,4,--minor-os-version,0 \
        -o "$out" "$@" start.c -lmsvcrt -lgdi32 -luser32 -lkernel32 -lgcc
}
build GAPST32.EXE -DMORE_TABLES gaps.c
build GAPSW32.EXE -DSPLIT_TABLES gaps.c
build INVM32.EXE -DMORE inv.c
build GAPSE32.EXE -DMORE_ERRORS gaps.c
build ONEM32.EXE -DONE_MORE gaps.c
build ONEMT32.EXE -DONE_TALL gaps.c
for bits in 8 16 24 32; do
    build DEPTH$bits.EXE -DBITS=$bits depth.c
done
