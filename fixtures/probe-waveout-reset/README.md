# Whether a waveOut device plays after waveOutPause and waveOutReset

Betrayal in Antara (1997) opens its device, calls `waveOutPause` and
`waveOutReset`, writes its blocks and never calls `waveOutRestart`. Its
films take their time from `waveOutGetPosition`. This probe shows whether a
device plays after `waveOutPause`, `waveOutReset` and `waveOutRestart` in
different orders.

`wavreset.c` is the source of a 16-bit and a 32-bit program. `build.sh`
builds `WAVRES16.EXE` with Open Watcom, and `build32.cmd` builds
`WAVRES32.EXE` with Visual Studio 2019. Run each with
`tools/guest_probe.py` (`docs/guest-probes.md`) from `C:\PRB`. The logs are
`C:\PRB\WAVRES16.TXT` and `C:\PRB\WAVRES32.TXT`, and end with `done`.

Each line is one device, opened new without a callback for 8-bit mono sound
at 22,050 Hz, first as the wave mapper and then as device 0. The letters say
what was called: P is `waveOutPause`, R is `waveOutReset`, S is
`waveOutRestart`, W is `waveOutWrite` of a block of one second, C is
`waveOutClose`, and `-` is a wait of 150 ms. The calls' results follow, then
the position in bytes at once and 100, 200 and 400 ms later, the flags of
the three blocks, and what `waveOutClose` returned after a last reset.

The 32-bit program's lines that start with w open the device with a callback
function, which writes the second block when the first is done. They end with
the first block's flags in that function.

`results-win98se-86box-16.txt` and `-32.txt` are the logs on Windows 98 SE
(English) in 86Box 6.0, the standard machine of `tools/guest_probe.py` with
a Sound Blaster 16. `results-rust-dos-main-*.txt` and
`results-rust-dos-branch-*.txt` are those of the built-in Windows without
and with the change to `waveOutReset`.

## What Windows 98 SE does

The 16-bit and the 32-bit program, and the mapper and device 0, agree on
what plays and on what the calls return:

- A block written after `waveOutPause` doesn't play (PW) until
  `waveOutRestart` (PWS).
- `waveOutReset` ends a pause. A block written after it plays without a
  `waveOutRestart` (PRW, PPRW, PWRW, W-PRW).
- A `waveOutPause` after the reset holds as usual (RPW, PRPW, W-PRPW).
- `waveOutRestart` on a device that isn't paused changes nothing (SW, PRWS,
  PRSW).
- The reset puts the position back to 0 and marks the blocks done (PWR,
  W-R, W-PR).
- A block that the callback function writes during the reset of a paused
  device plays too (wPWR).
- `waveOutClose` with a block in the queue returns WAVERR_STILLPLAYING (33)
  and leaves the device as it is, paused or not (WC, PWC, PWCS).

In this 86Box the position stops at about 2,000 to 2,700 bytes. So a position
above 0 shows that the device plays, and nothing more. The probe doesn't
wait for a block's end. After a pause in the middle of a block (W-P, W-PS,
wPWRP) the position still rises to about 2,200 bytes. The log doesn't
explain that, so it doesn't settle what such a pause does.

## What rust-dos does differently

- The position goes on for as long as the probe watches it, and stands
  still after a pause in the middle of a block (W-P, wPWRP).
- Where the block plays, the position is 0 right after the write. Windows 98
  SE gives 22 or 23, and 48 in wPWRP.
- The flags of a done block have no 1000h (#5534). Windows 98 SE sets it for
  the 32-bit program on a device without a callback, and not on one with a
  callback function.
