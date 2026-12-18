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
it in the current folder. The program that ran has the XXH3-128
`8f7678c8d72afbddd57d6c972d3157a5`. It ran once on each of two
machines, started from Start > Run:

- `results-win98se.txt`: Windows 98 SE (4.10.2222) booted in rust-dos
  at d5467d42 (`machine=svga_s3`, `cpu=pentium_ii`, `cycles=max`, a
  Sound Blaster 16).
- `results-86box-win98se.txt`: Windows 98 SE (4.10.2222) in 86Box 6.0
  (an AX6BC board, a Pentium II at 350 MHz, a Voodoo3 3000 and a Sound
  Blaster 16 PnP). The image had been used for other programs before,
  so it isn't a fresh install. 86Box ran at about three quarters of
  real time.

The probe writes its log with CRLF line ends, and the logs are
committed with LF. The comment at the top of `tickprb.c` was changed
after the runs.

## Results

- **Both clocks moved on in steps of 1 ms in every phase**, on both
  machines. In rust-dos, each phase had 2000 steps in its two seconds,
  and no longer one. In 86Box, the first three phases had the same, and
  the last had 1982 steps of 1 ms and five of 2 to 7 ms, the moments
  when 86Box fell behind its host. The period asked for made no
  difference. The game's timer callback came 40 times in its phase's
  two seconds, once each 50 ms, on both.
- So on Windows 98 SE, a frame shorter than 20 ms can be 1 to 3 steps
  of 5 ms by GetTickCount, and one of 5 to 15 ms always is, as on the
  built-in Windows, whose GetTickCount counts the milliseconds of the
  machine's clock. The divide comes on Windows 98 too, whenever the
  frame before the quit is that many steps.
- `fixtures/probe-win16-ticks/` found steps of 5 ms on a new install
  of Windows 98 SE in 86Box, and of 1 ms after `timeBeginPeriod(1)`.
  Its README gives a possible cause of the difference, which neither
  probe shows.

## What it doesn't show

- Both machines are emulated: rust-dos's PIT and 86Box's, which
  Windows 98 programs itself. The probe hasn't run on a real PC.
- It doesn't show which period another program or driver had asked for
  before it started. Windows' own drivers ran as they do at every boot;
  no other program was started.
