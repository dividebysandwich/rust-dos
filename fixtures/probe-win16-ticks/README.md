# How Windows' millisecond clocks move on

These probes are for the shim `Win31Ticks`
(`src/win32/shims/win31.rs`). They record how often the clocks that a
Windows program reads in milliseconds move on: USER's GetTickCount and
GetCurrentTime, SYSTEM.DRV's GetSystemMSecCount and MMSYSTEM's
timeGetTime for a Win16 program, and GetTickCount and timeGetTime for a
Win32 one.

## The programs

- `ticks.c`, a Win16 program, records 40 changes in a row of
  GetTickCount, each with the step from the value before and timeGetTime
  when it was seen, then 40 of GetCurrentTime and 40 of
  GetSystemMSecCount (SYSTEM.DRV's ordinal 6, found with
  GetProcAddress). It then runs a loop for 2000 ms of timeGetTime and
  writes how far GetTickCount and GetCurrentTime moved meanwhile. It
  writes to `C:\TICKS.TXT` and exits Windows, or with the command line
  `w98` to `C:\PRB\T16.TXT` and stays.
- `ticks32.c`, a Win32 program, records 40 changes in a row of
  GetTickCount and then of timeGetTime, the 2000 ms loop, and both again
  after `timeBeginPeriod(1)`. It then runs `C:\PRB\TICKS.EXE w98`, waits
  for it, and copies its log after its own, to `C:\PRB\TICKS.TXT`.
- `msgtime.c`, a Win16 program, posts itself a message 20 times
  (PostAppMessage, then GetMessage) and writes the message's time and
  GetMessageTime with GetTickCount before the post and after
  GetMessage. It then runs a timer of 10 ms with a callback for 20 calls
  and writes the time DispatchMessage gives the callback, the WM_TIMER's
  time and GetTickCount in the callback. Last, it records 40 changes in
  a row of TOOLHELP's TimerCount. It writes to `C:\MSGTIME.TXT` and
  exits Windows, or with the command line `stay` stays.
- `timers.c`, a Win16 program, sets a timer with a callback for each
  period of 1, 10, 54, 55, 56, 60, 100, 110, 120, 150, 165 and 1000 ms
  and writes 12 of its calls, each with the time DispatchMessage gives
  the callback, its step from the call before, GetTickCount and
  timeGetTime. It writes to `C:\TIMERS.TXT`, and exits Windows or with
  `stay` stays.

Both were built with Open Watcom C 2.0 beta (December 2026):

    wcl -bt=windows -l=windows -zW ticks.c mmsystem.lib
    wcl386 -bt=nt -l=nt_win ticks32.c winmm.lib
    wcl -bt=windows -l=windows -zW msgtime.c mmsystem.lib toolhelp.lib
    wcl -bt=windows -l=windows -zW timers.c mmsystem.lib

Open Watcom's linker gives the Win32 program subsystem version 4.0,
which Windows 98 needs.

## Where they ran

- **Windows for Workgroups 3.11** (German) on 86Box 6.0: a Lucky Star
  LS-486E with a 486DX2-66, an SB16 and a Diamond Stealth64 with its
  own driver at 800x600 in 256 colours, enhanced mode. `ticks.c` ran
  as `win a:\ticks.exe` from a floppy: `results-wfw311-86box.txt`;
  `msgtime.c` and `timers.c` the same way:
  `results-msgtime-wfw311-86box.txt`, `results-timers-wfw311-86box.txt`.
- **Windows for Workgroups 3.11** (English OEM) on MS-DOS 6.22, on 86Box
  6.0: the same LS-486E and 486DX2-66 with an S3 Trio64 and S3's own
  driver at 640x480 in 256 colours, enhanced mode, no sound card (the
  machine of `fixtures/probe-gdi-blit`'s and
  `fixtures/probe-win16-resource-time`'s Windows 3.1 results). Each
  program ran from WIN.INI's `run=` on a fresh copy of the machine, by
  `fixtures/probe-gdi-upload/run_board.py` with the depth 0:
  `results-wfw311-486-trio64.txt`,
  `results-msgtime-wfw311-486-trio64.txt` and
  `results-timers-wfw311-486-trio64.txt`.
- **Windows 98 SE** (English), a new install on 86Box 6.0, on the
  standard machine of `tools/guest_probe.py`: `ticks32.c` started from
  WIN.INI's `run=` line by the script: `results-win98se-86box.txt`.
- **Windows 98 SE** and **Windows 95** (OSR 2.5) on 86Box 6.0, the same
  machine with a Voodoo3: `timers.c` with `stay`, started the same way:
  `results-timers-win98se-86box.txt`, `results-timers-win95-86box.txt`.
- **rust-dos**, main at 46dc4282e, the same run of `tools/guest_probe.py`
  on its built-in Windows 98 SE: `results-rust-dos-main.txt`.
- **rust-dos** with this change and `windows_shims=win31`: `ticks.c` with
  `w98`, started from `[autoexec]`: `results-rust-dos-win31.txt`;
  `msgtime.c` and `timers.c` with `stay`:
  `results-msgtime-rust-dos-win31.txt`,
  `results-timers-rust-dos-win31.txt`.
- **rust-dos**, main at 46dc4282e, `timers.c` the same way:
  `results-timers-rust-dos-main.txt`.

## What they found

| System | GetTickCount (Win16) | GetCurrentTime | GetSystemMSecCount | timeGetTime | GetTickCount (Win32) |
|---|---|---|---|---|---|
| WfW 3.11 | 55 ms, about every thirteenth 54 | the same | the same | 1 ms | |
| Windows 98 SE | 5 ms | 5 ms | 5 ms | 1 ms | 5 ms, 1 ms after `timeBeginPeriod(1)` |
| rust-dos main | 1 ms | 1 ms | 1 ms | 1 ms | 1 ms |
| rust-dos, `win31` | 55 ms, about every thirteenth 54 | the same | the same | 1 ms | |

On Windows 3.11 the steps are those of the PC's timer, which ticks
every 65536 counts of the PIT at 1193182 Hz (54.925401 ms). The
milliseconds are the ticks so far times 54.925, rounded down: all 120
values fit that, while the PIT's own tick length misses five of them
(5876, 7359, 8073, 9556 and 10270), so Windows counts 54.925 ms a tick.
They move on by 55 and about every thirteenth time by 54 (7.5% of the
steps). Over 2000 ms of timeGetTime, GetTickCount and GetCurrentTime
moved 1977 ms. The step of 110 ms in its second line is a tick the
program missed while it wrote the line before. The branch with the shim
gives the same steps, 37 of 55 ms and 3 of 54 in each call's 40, and
1977 ms over 2000.

On Windows 98 SE, the Win32 program's first steps of GetTickCount are
shorter than 5 ms (pairs such as 4 and 1, or 3 and 2), while Windows is
still busy after its start; its later steps and all of the Win16
program's are 5 ms.

`fixtures/probe-tick-steps/` measured otherwise on Windows 98 SE in
86Box: GetTickCount in steps of 1 ms in every phase, before any period
was asked for too. That image had been used for other programs, while
this one was a new install, on which a period of 1 ms
(`timeBeginPeriod(1)`) also made the steps 1 ms. A period is
Windows-wide, so something on the used image that keeps a period of
1 ms, a driver or a program started with Windows, would give what that
probe saw. Neither probe shows that, so work on the Windows 98 clock
(#3704, #2809) should take both results as what two machines gave, and
probe which drivers and programs were loaded before following either.

On Windows 3.11, a message's time and GetMessageTime are GetTickCount
at the time it was posted, in the same whole ticks, and a timer's
callback gets the WM_TIMER's time, which is GetTickCount there too. A
timer of 10 ms comes once a tick. TOOLHELP's TimerCount moves on by
1 ms, with timeGetTime rather than GetTickCount.

A timer comes at the first tick at which GetTickCount has moved on its
period since its last call: one of 1, 10 or 54 ms once a tick, of 56,
60 or 100 ms every second tick, of 120 or 150 ms every third, of 1000
ms every nineteenth (1043 or 1044 ms). One of 55, 110 or 165 ms, which
is one, two or three steps of 55 ms, takes a tick more when a step of
54 ms falls in it. The first call of the first timer came 275 ms after
it was set, four ticks late, which the probe doesn't explain; the
other timers' first calls came on time.

On Windows 98 SE and 95 the 16-bit program's timers come at ticks 55 ms
apart too: one of 10, 54 or 55 ms once a tick, of 56, 60, 100 or 110 ms
every second tick, of 1000 ms every nineteenth. The rows of 1 and 10 ms
are uneven, as Windows was still busy starting. `../probe-window-timers`
has the same for a 32-bit program, in more detail. `timers.c` reads
GetTickCount only at the ticks, which are 11 steps of 5 ms apart, so its log
doesn't show how long the steps are.

At 46dc4282e rust-dos sent a timer at its period, and one of 1 ms every
10 ms. With `windows_shims=win31` the timers come at the same ticks as
on Windows 3.11, and the messages' times, the callbacks' and TimerCount
match its results too. Without it they come at Windows 98's ticks with
`window_timers=win98`, and at their periods with `fast`.

The English machine with the Trio64 gave the same results as the German
one with the Stealth64: steps of 55 ms and three of 54 ms in each
call's 40, all 120 values ticks times 54.925 rounded down, 1977 ms of
GetTickCount over 2000 ms of timeGetTime, messages' and timers' times
in the same ticks, TimerCount in steps of 1 ms, and each timer at the
same ticks (the 1000 ms timer every 1043 or 1044 ms). Its first timer
came on time, so the German machine's late first call (275 ms) isn't
Windows 3.1's rule. Two things differ with the machine: timeGetTime
was 1554 ms ahead of GetTickCount here, where it was 4390 ms ahead on
the German machine, which `Win31Ticks` copies; and GetTickCount read
714 to 768 ms when the programs started from `run=`, against 3844 to
3954 ms there, where they were started by hand from a floppy. Neither
probe shows which events the two clocks count from (#4006).
