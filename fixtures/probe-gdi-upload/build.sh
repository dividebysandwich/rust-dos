#!/bin/sh
# Builds every probe with Open Watcom: the Win16 and Win32 timing
# probes and their variants, the desktop depth changers, and the
# return, row and monochrome probes.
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
win32 -dSECTIONS -fe=CALY32.EXE cal.c winmm.lib
win32 -dFAILS -fe=CALF32.EXE cal.c winmm.lib
win32 -dCHECKPOINTS -fe=CALD32.EXE cal.c winmm.lib
win32 -dSECTION_STATE -fe=CALS32.EXE cal.c winmm.lib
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
rm -f ./*.o ./*.obj
