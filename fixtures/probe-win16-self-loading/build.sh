#!/bin/sh
# Builds SELFP2.EXE, SELFPE.EXE, SELFP12.EXE, SELFP16.EXE, SELFPAR.EXE
# and its copies SELFSML.EXE, SELFLIB.EXE and SELFRES.EXE in this folder;
# SELFI.EXE, SELFM.EXE, SELFN.EXE and SELFD.DLL, which SELFLIB starts and
# loads; and SELFO.EXE, SELFM2.EXE, SELFME.EXE, SELFL2.DLL, SELFLE.DLL
# and SELFLF.DLL, which SELFRES does. The segments of the libraries and
# of the programs but SELFPAR, SELFN and SELFO are assembled with fasm (on
# PATH) and put into NE files by mkself.py, the x of SELFPx being, in hex,
# the loader's options (loader.asm, boot_loads). SELFPAR, SELFN and SELFO
# are built with Open Watcom, WATCOM having its folder, and marked for
# Windows 3.10.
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
python mkself.py loader.bin libcode.bin SELFL2 2 SELFL2.DLL library
python mkself.py loader.bin libcode.bin SELFLE 14 SELFLE.DLL library
python mkself.py loader.bin libcode.bin SELFLF 22 SELFLF.DLL fixed
python mkself.py loader.bin code.bin SELFM2 22 SELFM2.EXE SELFL2
python mkself.py loader.bin code.bin SELFME 22 SELFME.EXE SELFLE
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
cp SELFPAR.EXE SELFRES.EXE
wcc -q -2 -bt=windows -ml -zW selfn.c
wlink option quiet system windows name SELFN.EXE file selfn \
    import DUNZIP DUNZIP.DUNZIP
wrc -q -31 -t SELFN.EXE
wcc -q -2 -bt=windows -ml -zW -dSELFO selfn.c
wlink option quiet system windows name SELFO.EXE file selfn \
    import DUNZIP SELFD.1
wrc -q -31 -t SELFO.EXE
rm -f selfn.obj
ls -l SELF*.EXE SELF*.DLL
