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
"$WATCOM_CL" -q -ms -bt=dos -fe=TK.EXE tk.c
"$WATCOM_CL" -q -ms -bt=dos -k4096 -fe=DEX.EXE dex.c
"$WATCOM_CL" -q -ms -bt=windows -l=windows -fe=CHW.EXE chw.c
rm -f ./*.o ./*.obj ./*.OBJ
