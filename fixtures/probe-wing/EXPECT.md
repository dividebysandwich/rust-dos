# WINGPRB: what each result would mean (written before the compile)

Windows 98 SE, one boot, the probe started from Start > Run, with the
real WinG files from the game's disc (Install\WING) next to it on the
share. The display's depth is logged first.

## biHeight from WinGRecommendDIBFormat

- **+1 (bottom-up)** at the logged depth: the emulator's built-in WinG,
  which always answers -1, differs from real WinG there, and should
  answer +1 at that depth.
- **-1 (top-down)**: real WinG answers as the emulator does. Then QB's
  fault would happen on Windows 98 too at that depth, and the emulator
  isn't changed for it: the cause is the game's (QB's) own.
- **Another value, or a return of 0**: recorded as it is; no emulator
  change from this probe alone.

## Other fields

- biBitCount 8 and biCompression 0 (BI_RGB) are what the emulator
  answers. Different values are recorded and compared with the
  emulator's.
- Fields left at 55555555 weren't written by the call. The emulator
  writes all ten fields of the header (zero for those after biBitCount),
  so a field that real WinG leaves alone is recorded.
- The two calls give the same answer, unless WinG profiles the display
  on its first call; a difference is recorded.

## Depth

- BITSPIXEL 16: the answer is the one for the case the game faults in.
- BITSPIXEL 8: the answer is for 8 bits; the 16-bit answer would need a
  second run at 16 bits.
- Any other depth: recorded; the answer may still depend on the depth.

## WinG's profile and the runs

The probe runs twice in a row at each depth, so a first-run profile
doesn't decide the answer alone. It logs WIN.INI's [WinG] section before
and after its calls, and SYSTEM.INI's display driver.

- If [WinG] is empty before the first run and has keys after it, WinG
  profiled the display on that run; the second run's answer is the one
  the game gets after its first start.
- If the answer changes between the two runs, both are recorded, and
  the later one counts for the emulator's steady state.
- If the answer differs between 8 and 16 bits, the emulator should
  answer by the desktop's depth.

## Second boot: the game's own install (written before that boot)

The probe binary and EXPECT of the first boot are unchanged. This boot
installs the Windows 3.1 version with its own installer (the setup
files with S_FORCE_SYSTEM = Win31, as in the emulator's install), so
WinG is set up as the game's installer does it, then runs WINGPRB twice
at the desktop's depth and twice at 16 bits, and plays one case travel
at 16 bits if the game starts.

- If WING.DLL still doesn't load after the install: stop, no answer.
- The game's travel to the next state at 16 bits: a #GP in QB.QTC (a
  fault box or the game ending) means QB's fault is the game's own on
  real Windows 98 too; no fault means real Windows passes QB a step it
  handles, and the probe's biHeight says from where.
