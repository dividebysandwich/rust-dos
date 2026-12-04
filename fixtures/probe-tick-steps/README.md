# The steps of GetTickCount and timeGetTime on Windows 98 SE

This probe was for #2809. Hardcore 4x4 ended with a divide error once
when a race was quit. The question was whether the emulator's clock
made it, or whether Windows 98 would give the game the same values.

The game takes a frame's length from `GetTickCount() / 5`, in steps of
5 ms, times 0.3, so that a frame of 1/60 s is about 1.0. When a race is
quit, it truncates that length to a whole number, starts a palette fade
over 4 times as many frames, and divides by that count. A frame that
ends 1 to 3 steps after the one before it gives 0.3, 0.6 or 0.9, which
truncate to 0, and the fade divides by 0. By GetTickCount, a frame of 5
to 15 ms is always 1 to 3 steps, and one of 1 to 4 or 16 to 19 ms is
sometimes, depending on where it starts in a step. A frame of 0 steps
is taken as 1.0, and one of 20 ms or more is at least 4 steps. So the
divide can only come if GetTickCount moves on in steps of less than
20 ms.

`tickprb.c` reads GetTickCount and timeGetTime in a loop for about two
seconds, four times: with no timer period asked for, with the period and
the periodic timer that the game sets up (`timeBeginPeriod(50)`, and
`timeSetEvent` with 50 ms and a resolution of 10 ms), with a period of
1 ms, and with none again. For each clock, it logs how many times each
step (a change from one read to the next) came. No test checks the
results.

`TICKPRB.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder. It ran once, in one boot of Windows 98 SE
(4.10.2222) in rust-dos (`machine=svga_s3`, `cpu=pentium_ii`,
`cycles=max`), started from Start > Run. The log is
`results-win98se.txt`. The probe writes it with CRLF line ends, and it
is committed with LF. The comment at the top of `tickprb.c` was
changed after the run.

## Results

- **Both clocks moved on in steps of 1 ms in every phase**, 2000 steps
  in each two seconds, and no longer step. The period asked for made no
  difference. The game's timer callback came 40 times in its phase's
  two seconds, once each 50 ms.
- So on Windows 98 SE, a frame shorter than 20 ms can be 1 to 3 steps
  of 5 ms by GetTickCount, and one of 5 to 15 ms always is, as on the
  built-in Windows, whose GetTickCount counts the milliseconds of the
  machine's clock. The divide comes on Windows 98 too, whenever the
  frame before the quit is that many steps.

## What it doesn't show

- The machine's timer here is rust-dos's emulated PIT, which Windows 98
  programs itself. The probe hasn't run on a real PC.
- It doesn't show which period another program or driver had asked for
  before it started. Windows' own drivers ran as they do at every boot;
  no other program was started.
