#!/bin/sh
# Builds SELFP2.EXE, SELFPE.EXE, SELFP12.EXE, SELFP16.EXE, SELFPAR.EXE
# and its copies SELFSML.EXE, SELFLIB.EXE, SELFRES.EXE and SELFREI.EXE in
# this folder; SELFI.EXE, SELFM.EXE, SELFN.EXE and SELFD.DLL, which
# SELFLIB starts and loads; SELFO.EXE, SELFM2.EXE, SELFME.EXE, SELFL2.DLL,
# SELFLE.DLL and SELFLF.DLL, which SELFRES does; and SELFOE.EXE, SELFDE.DLL
# and SELFD2.DLL, which SELFREI does; and SELFSTK.EXE, SELFPAR's copy that
# starts SELFT1.EXE to SELFT4.EXE, SELFT6.EXE, SELFN1.EXE to SELFN9.EXE
# and SELFNA.EXE to SELFND.EXE and loads SELFT5.DLL, which have other
# stacks and heaps (sizes.py). The segments of the self-loading modules
# are assembled with fasm (on PATH) and put into NE files by mkself.py,
# the x of SELFPx being, in hex, the loader's options (loader.asm,
# boot_loads). SELFPAR and the modules made from selfn.c are built with
# Open Watcom, WATCOM having its folder, and marked for Windows 3.10.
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
python mkself.py loader.bin code.bin SELFT1 22 SELFT1.EXE STACK=4000
python mkself.py loader.bin code.bin SELFT2 22 SELFT2.EXE HEAP=200 STACK=800
python mkself.py loader.bin code.bin SELFT3 22 SELFT3.EXE HEAP=2000
python mkself.py loader.bin code.bin SELFT4 22 SELFT4.EXE SP=1100
python mkself.py loader.bin libcode.bin SELFT5 22 SELFT5.DLL library \
    STACK=1000
python mkself.py loader.bin code.bin SELFT6 22 SELFT6.EXE STACK=0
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
cp SELFPAR.EXE SELFREI.EXE
cp SELFPAR.EXE SELFSTK.EXE
wcc -q -2 -bt=windows -ml -zW selfn.c
wlink option quiet system windows name SELFN.EXE file selfn \
    import DUNZIP DUNZIP.DUNZIP
wrc -q -31 -t SELFN.EXE
wcc -q -2 -bt=windows -ml -zW -dSELFO selfn.c
wlink option quiet system windows name SELFO.EXE file selfn \
    import DUNZIP SELFD.1
wrc -q -31 -t SELFO.EXE
wlink option quiet system windows name SELFOE.EXE file selfn \
    import DUNZIP SELFLE.1
wrc -q -31 -t SELFOE.EXE
wcc -q -2 -bt=windows -ml -bd -zu -zc -dSELFDLL selfn.c
wlink option quiet system windows_dll name SELFDE.DLL file selfn \
    import DUNZIP SELFLE.1
wlink option quiet system windows_dll name SELFD2.DLL file selfn \
    import DUNZIP SELFL2.1
wrc -q -31 -t SELFDE.DLL
wrc -q -31 -t SELFD2.DLL
wcc -q -2 -bt=windows -ml -zW -dSELFSTK selfn.c
wlink option quiet system windows option stack=2048, heapsize=1024 \
    name SELFN1.EXE file selfn
wlink option quiet system windows option stack=16384, heapsize=1024 \
    name SELFN2.EXE file selfn
wrc -q -31 -t SELFN1.EXE
wrc -q -31 -t SELFN2.EXE
python sizes.py SELFN1.EXE SELFN3.EXE DATA=EF10
python sizes.py SELFN1.EXE SELFN4.EXE DATA=E000 HEAP=1000
python sizes.py SELFN1.EXE SELFN5.EXE DATA=E700
python sizes.py SELFN1.EXE SELFN6.EXE DATA=EC00 HEAP=0
python sizes.py SELFN1.EXE SELFN7.EXE DATA=EF10 SP=EF00
python sizes.py SELFN1.EXE SELFN8.EXE DATA=E800
python sizes.py SELFN1.EXE SELFN9.EXE DATA=E7FE
python sizes.py SELFN1.EXE SELFNA.EXE DATA=0 HEAP=0 STACK=6000
python sizes.py SELFN1.EXE SELFNB.EXE HEAP=FFFF
python sizes.py SELFN1.EXE SELFNC.EXE DATA=E7EE
python sizes.py SELFN1.EXE SELFND.EXE DATA=E7F0
rm -f selfn.obj
ls -l SELF*.EXE SELF*.DLL
