#!/bin/sh
# Builds every probe with Open Watcom: the Win16 and Win32 timing
# probes and their variants, the desktop depth changers, and the
# return, row, monochrome, LoadBitmap and edge-case probes. The
# pictures of LoadBitmap's and the edge-case probe come from genbmp.py.
set -eu
cd "$(dirname "$0")"
: "${WATCOM:?Set WATCOM to the Open Watcom installation}"
export PATH="$WATCOM/binl64:$PATH"

win16() {
    INCLUDE="$WATCOM/h:$WATCOM/h/win" wcl -q -bt=windows -l=windows -ms -wx -k16384 "$@"
}
win32() {
    INCLUDE="$WATCOM/h:$WATCOM/h/nt" wcl386 -q -bt=nt -l=nt_win -wx "$@"
}

win16 -fe=CAL16.EXE cal.c mmsystem.lib
win32 -fe=CAL32.EXE cal.c winmm.lib
# Each source, size and target (CALX32), DIB sections with a fresh DC a
# case (CALY32), the failing calls (CALF32), and the base cases with
# checkpoints (CALD32) and the screen DC's state between them (CALS32).
win32 -dEXTRA -fe=CALX32.EXE cal.c winmm.lib
win32 -dEXTRA -dSECTIONS -fe=CALY32.EXE cal.c winmm.lib
win32 -dFAILS -fe=CALF32.EXE cal.c winmm.lib
win32 -dEXTRA -dCHECKPOINTS -fe=CALD32.EXE cal.c winmm.lib
# DIB sections and DIBs of fewer colors, and of the same ones (CALT32).
win32 -dTABLES -fe=CALT32.EXE cal.c winmm.lib
# Calls of few lines, changing color tables, and CBM_INIT on a DC that
# makes 1-bit bitmaps (CALP16, CALP32), and fewer RLE lines
# into a monochrome bitmap, which can crash (CALPM32); DIB sections on Win16 (CALY16).
win16 -dPARTIAL -fe=CALP16.EXE cal.c mmsystem.lib
win32 -dPARTIAL -fe=CALP32.EXE cal.c winmm.lib
win32 -dPARTIAL_MONO -fe=CALPM32.EXE cal.c winmm.lib
win16 -dEXTRA -dSECTIONS -fe=CALY16.EXE cal.c mmsystem.lib
# The failing calls on Win16 (CALF16), and CBM_INIT into monochrome
# bitmaps (CALM16, CALM32).
win16 -dFAILS -fe=CALF16.EXE cal.c mmsystem.lib
win16 -dINIT_MONO -fe=CALM16.EXE cal.c mmsystem.lib
win32 -dINIT_MONO -fe=CALM32.EXE cal.c winmm.lib
win32 -dEXTRA -dSECTION_STATE -fe=CALS32.EXE cal.c winmm.lib
# Windows for Workgroups 3.11: the gaps of CAL16's cases (CALW16), and
# CAL16 without the calls past the DIB's end, after which WfW stopped at
# 16 and 32 bits a pixel and on the Pentium II (CALS16).
win16 -dWIN31_GAPS -fe=CALW16.EXE cal.c mmsystem.lib
win16 -dNO_OVERRUN -fe=CALS16.EXE cal.c mmsystem.lib
# What CALW16 left open there (CALV16, #4741), and what CALV16's results
# raised about parts of RLE pictures and scaling (CALU16).
win16 -dWIN31_MORE -fe=CALV16.EXE cal.c mmsystem.lib
win16 -dWIN31_MORE -dSTRETCHES -fe=CALU16.EXE cal.c mmsystem.lib
for bits in 8 16 24 32; do
    win32 -dBITS=$bits -fe=DEPTH$bits.EXE depth.c
done
win16 -fe=RET16.EXE ret.c
win32 -fe=RET32.EXE ret.c
win16 -fe=ROWS16.EXE rows.c
win32 -fe=ROWS32.EXE rows.c
win32 -dMORE -fe=ROWSM32.EXE rows.c
win16 -fe=MONO16.EXE mono.c
win32 -fe=MONO32.EXE mono.c
win16 -dMORE -fe=MONOM16.EXE mono.c
win32 -dMORE -fe=MONOM32.EXE mono.c
python3 genbmp.py
win16 -fe=LOAD16.EXE load.c mmsystem.lib
INCLUDE="$WATCOM/h:$WATCOM/h/win" wrc -q -bt=windows -r load.rc -fo=load16.res
wrc -q -bt=windows load16.res LOAD16.EXE
win32 -fe=FIRST32.EXE first.c winmm.lib
win32 -fe=LOAD32.EXE load.c winmm.lib
INCLUDE="$WATCOM/h:$WATCOM/h/nt" wrc -q -bt=nt -r load.rc -fo=load32.res
wrc -q load32.res LOAD32.EXE
win16 -fe=EDGE16.EXE edge.c
wrc -q -bt=windows load16.res EDGE16.EXE
win32 -fe=EDGE32.EXE edge.c
wrc -q load32.res EDGE32.EXE
win32 -dCLEAR -fe=CLEAR32.EXE edge.c
wrc -q load32.res CLEAR32.EXE
win32 -fe=HUGE32.EXE huge.c
win32 -fe=MODES32.EXE modes.c
win32 -fe=INV32.EXE inv.c
win16 -ml -fe=GAPS16.EXE gaps.c
win16 -ml -dMORE_TABLES -fe=GAPST16.EXE gaps.c
win32 -fe=GAPS32.EXE gaps.c
win32 -dONE_BIT -fe=ONEBIT32.EXE gaps.c
rm -f ./*.o ./*.obj ./*.res ./*.BMP
