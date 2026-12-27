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
`waveOutRestart`, W is `waveOutWrite` of a block of one second, and `-` is a
wait of 150 ms. The calls' results follow, then the position in bytes at
once and 100, 200 and 400 ms later, and the flags of the three blocks.

`results-win98se-86box-16.txt` and `-32.txt` are the logs on Windows 98 SE
(English) in 86Box 6.0, the standard machine of `tools/guest_probe.py` with
a Sound Blaster 16. `results-rust-dos-main-*.txt` and
`results-rust-dos-branch-*.txt` are those of the built-in Windows without
and with the change to `waveOutReset`.

## What Windows 98 SE does

The 16-bit and the 32-bit program, and the mapper and device 0, agree:

- A block written after `waveOutPause` doesn't play (PW) until
  `waveOutRestart` (PWS).
- `waveOutReset` ends a pause. A block written after it plays without a
  `waveOutRestart` (PRW, PPRW, PWRW, W-PRW).
- A `waveOutPause` after the reset holds as usual (RPW, PRPW, W-PRPW).
- `waveOutRestart` on a device that isn't paused changes nothing (SW, PRWS,
  PRSW).
- The reset puts the position back to 0 and marks the blocks done (PWR,
  W-R, W-PR).

In this 86Box a block stops after about 2,200 bytes, as the sound card's
interrupt doesn't come. So a position above 0 shows that the device plays,
and nothing more. The lines with W-P and W-PS show the card's stop, not what
a pause in the middle of a block does.

## What rust-dos does differently

- The position goes on to the block's end, as on a card that works.
- It is 0 right after the write, where Windows 98 SE gives 22 to 50.
- The flags of a done block have no 1000h, which Windows 98 SE sets for the
  32-bit program.
