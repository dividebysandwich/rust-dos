#!/bin/sh
# Builds the probe's programs in this folder: the Win32 ones with MinGW
# (MINGW, i686-w64-mingw32-gcc by default), the DOS and the Windows 3.1
# ones with OpenWatcom's wcl (WATCOM_CL), whose WATCOM and INCLUDE are set.
set -e
: "${MINGW:=i686-w64-mingw32-gcc}" "${WATCOM_CL:=wcl}"
$MINGW -O1 -s -static -o CHC.EXE chd.c -mconsole
$MINGW -O1 -s -static -o CHG.EXE chd.c -mwindows
$MINGW -O1 -s -static -o WSX.EXE wsx.c -mwindows
cp WSX.EXE WSX2.EXE
cp WSX.EXE WSX3.EXE
cp WSX.EXE WSX4.EXE
cp WSX.EXE WSX5.EXE
cp WSX.EXE WSX6.EXE
cp WSX.EXE WSX7.EXE
# CHC.EXE as a library (IMAGE_FILE_DLL), as a program for another
# processor, and, with CHG.EXE, as one that needs a DLL that isn't there.
python -c "
d = bytearray(open('CHC.EXE', 'rb').read())
import re
g = open('CHG.EXE', 'rb').read()
for name, data in [('NODLL.EXE', d), ('NODLLG.EXE', g)]:
    open(name, 'wb').write(re.sub(rb'(?i)msvcrt.dll', b'msvcrq.dll', data))
pe = int.from_bytes(d[60:64], 'little')
open('ALPHA.EXE', 'wb').write(d[:pe + 4] + b'\x84\x01' + d[pe + 6:])
d[int.from_bytes(d[60:64], 'little') + 23] |= 0x20
open('BAD.EXE', 'wb').write(d)"
"$WATCOM_CL" -q -ms -bt=dos -fe=TK.EXE tk.c
"$WATCOM_CL" -q -ms -bt=dos -k4096 -fe=DEX.EXE dex.c
"$WATCOM_CL" -q -ms -bt=windows -l=windows -fe=CHW.EXE chw.c
rm -f ./*.o ./*.obj ./*.OBJ
