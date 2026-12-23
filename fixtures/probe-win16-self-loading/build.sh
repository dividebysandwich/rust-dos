#!/bin/sh
# Builds SELFP2.EXE, SELFPE.EXE, SELFP12.EXE, SELFP16.EXE, SELFPAR.EXE
# and its copies SELFSML.EXE and SELFLIB.EXE in this folder, and
# SELFI.EXE, SELFM.EXE, SELFN.EXE and SELFD.DLL, which SELFLIB starts and
# loads. The segments of SELFD and of the programs but SELFPAR and SELFN
# are assembled with fasm (on PATH) and put into NE files by mkself.py,
# the x of SELFPx being, in hex, the loader's options (loader.asm,
# boot_loads). SELFPAR and SELFN are built with Open Watcom, WATCOM having
# its folder, and marked for Windows 3.10.
set -e
fasm loader.asm loader.bin
fasm code.asm code.bin
for n in 2 14 18 22; do
    x=$(printf %X $n)
    python mkself.py loader.bin code.bin SELFP$x $n SELFP$x.EXE
done
python mkself.py loader.bin code.bin SELFI 54 SELFI.EXE DUNZIP
python mkself.py loader.bin code.bin SELFM 22 SELFM.EXE SELFD
fasm libcode.asm libcode.bin
python mkself.py loader.bin libcode.bin SELFD 22 SELFD.DLL library
rm -f loader.bin code.bin libcode.bin
ow=$(cygpath -u "$WATCOM")
WATCOM=$(cygpath -w "$ow")
PATH="$ow/binnt64:$PATH"
INCLUDE="$(cygpath -w "$ow/h");$(cygpath -w "$ow/h/win")"
export WATCOM PATH INCLUDE
rm -f ./selfpar.obj ./SELFPAR.EXE
wcl -q -2 -bt=windows -ml -zW -l=windows -fe=SELFPAR.EXE selfpar.c \
    toolhelp.lib
wrc -q -31 -t SELFPAR.EXE
cp SELFPAR.EXE SELFSML.EXE
cp SELFPAR.EXE SELFLIB.EXE
wcc -q -2 -bt=windows -ml -zW selfn.c
wlink option quiet system windows name SELFN.EXE file selfn \
    import DUNZIP DUNZIP.DUNZIP
wrc -q -31 -t SELFN.EXE
rm -f selfn.obj
ls -l SELF*.EXE SELFD.DLL
