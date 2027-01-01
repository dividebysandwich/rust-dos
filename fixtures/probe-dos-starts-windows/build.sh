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
cp WSX.EXE WSX8.EXE
cp WSX.EXE WSX9.EXE
cp WSX.EXE WSX10.EXE
cp WSX.EXE WSX11.EXE
cp WSX.EXE WSX12.EXE
cp WSX.EXE WSX13.EXE
cp WSX.EXE WSX14.EXE
cp WSX.EXE WSX15.EXE
cp WSX.EXE WSX16.EXE
cp WSX.EXE WSX17.EXE
cp WSX.EXE WSX18.EXE
# CHC.EXE as a library (IMAGE_FILE_DLL), as a program for another
# processor, as one that needs a DLL that isn't there or a function that
# the DLL doesn't have, and cut to its first 4 KB. The same of CHG.EXE.
python -c "
d = bytearray(open('CHC.EXE', 'rb').read())
import re
g = open('CHG.EXE', 'rb').read()
for name, data in [('NODLL.EXE', d), ('NODLLG.EXE', g)]:
    open(name, 'wb').write(re.sub(rb'(?i)msvcrt.dll', b'msvcrq.dll', data))
pe = int.from_bytes(d[60:64], 'little')
open('ALPHA.EXE', 'wb').write(d[:pe + 4] + b'\x84\x01' + d[pe + 6:])
stub = open('ALPHA.EXE', 'rb').read()
assert stub.count(b'\xb8\x01\x4c\xcd\x21') == 1
stub = stub.replace(b'\xb8\x01\x4c\xcd\x21', b'\xb8\x05\x4c\xcd\x21')
open('ALPHA5.EXE', 'wb').write(stub)
at = int.from_bytes(g[60:64], 'little')
open('ALPHAG.EXE', 'wb').write(g[:at + 4] + b'\x84\x01' + g[at + 6:])
for name, data in [('NOFUNC.EXE', d), ('NOFUNCG.EXE', g)]:
    changed = bytes(data).replace(b'GetTickCount\0', b'GetTickCounx\0')
    assert changed != bytes(data)
    open(name, 'wb').write(changed)
for name, data in [('HALF.EXE', d), ('HALFG.EXE', g)]:
    open(name, 'wb').write(data[:4096])
d[int.from_bytes(d[60:64], 'little') + 23] |= 0x20
open('BAD.EXE', 'wb').write(d)"
"$WATCOM_CL" -q -ms -bt=dos -fe=TK.EXE tk.c
"$WATCOM_CL" -q -ms -bt=dos -k4096 -fe=DEX.EXE dex.c
"$WATCOM_CL" -q -ms -bt=windows -l=windows -fe=CHW.EXE chw.c
head -c 4096 CHW.EXE > HALFW.EXE
# A PIF of QS.BAT, which closes its window, and the program that loads its
# own segments of ../probe-win16-self-loading, with fasm.
python -c "
p = bytearray(0x171)
p[2:32] = b'QPIF'.ljust(30)
p[32:36] = (128).to_bytes(2, 'little') * 2
program = b'C:' + bytes([92]) + b'WS' + bytes([92]) + b'QS.BAT'
p[36:36 + len(program)] = program
p[0x63] = 0x10
p[0x65:0x65 + 5] = program[:5]
p[0xE6:0xEE] = bytes([1, 0, 255, 25, 80, 0, 0, 7])
def record(name, following, at, size):
    words = b''.join(n.to_bytes(2, 'little') for n in (following, at, size))
    return name.ljust(16, bytes(1)) + words
p += record(b'MICROSOFT PIFEX', 0x187, 0, 0x171)
p += record(b'WINDOWS 286 3.0', 0x1A3, 0x19D, 6) + bytes(6)
p += record(b'WINDOWS 386 3.0', 0xFFFF, 0x1B9, 0x68)
e = [0xFFFF, 0, 0xFFFF, 0, 100, 50, 0xFFFF, 0, 0xFFFF, 0, 0x1002, 0x1F]
p += b''.join(n.to_bytes(2, 'little') for n in e).ljust(0x68, bytes(1))
open('QPIF.PIF', 'wb').write(p)"
fasm ../probe-win16-self-loading/loader.asm loader.bin
fasm ../probe-win16-self-loading/code.asm code.bin
python ../probe-win16-self-loading/mkself.py loader.bin code.bin SELFP16 22 SELFP16.EXE
rm -f loader.bin code.bin ./*.o ./*.obj ./*.OBJ
