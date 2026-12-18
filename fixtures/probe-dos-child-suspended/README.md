# A DOS program a Windows program starts, on Windows 98 SE

This probe was for #4154. Crimson Skies' setup starts a batch file that
deletes the setup's own program with `CreateProcessA` and the flags
2Ch (CREATE_SUSPENDED, DETACHED_PROCESS and NORMAL_PRIORITY_CLASS),
then ends. The batch file loops until its DEL succeeds, which it can
only once the setup has ended. The probe asks Windows 98 SE when a DOS
program that `CreateProcessA` started runs, whether CREATE_SUSPENDED
holds it, and whether the caller goes on while it runs.

`dossusp.c` starts `DSPW.COM` (`dspw.asm`) six times, with these flags
and command lines:

| Case | Flags | Command line |
|------|-------|--------------|
| A | 2Ch | `%COMSPEC% /C C:\DSP\DSPW.COM A`, as the setup does |
| B | 2Ch | `C:\DSP\DSPW.COM B` |
| C | 24h, CREATE_SUSPENDED | `C:\DSP\DSPW.COM C` |
| D | 28h, DETACHED_PROCESS | `C:\DSP\DSPW.COM D` |
| E | 20h | `C:\DSP\DSPW.COM E` |
| F | 30h, CREATE_NEW_CONSOLE | `C:\DSP\DSPW.COM F` |

`DSPW.COM` creates `C:\DSP\<case>1.TXT` as it starts, waits 36 timer
ticks (about 2 s) on INT 1Ah, creates `<case>2.TXT` and ends with 0.
For each case the probe logs how long `CreateProcessA` took, whether
the files are there as it returns, and when each appears, polling
every 50 ms. For a suspended start it polls for 3 s, logs the exit code
and a wait of 0 ms, calls `ResumeThread` on the thread handle and logs
what it gives, then polls again. Last, it waits up to 15 s for the
process and logs the wait's result and the exit code. The log is
`C:\DSP\DSP.TXT`.

`build.cmd` builds `DOSSUSP.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime, and
sets its subsystem version to 4.0 with
`fixtures/probe-kernel32-win98/subsys.py`. It builds `DSPW.COM` with
FASM 1.73.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy
of an installed disk image, and rust-dos ran the same program on its
built-in Windows 98 SE at the same time:

```
rust-dos-lock shared --name guest-probe-dossusp -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dos-child-suspended/dossusp.exe='C:\DSP\DOSSUSP.EXE' \
    --put fixtures/probe-dos-child-suspended/dspw.com='C:\DSP\DSPW.COM' \
    --run 'C:\DSP\DOSSUSP.EXE' --log 'C:\DSP\DSP.TXT' --done done \
    --timeout 300 \
    --out fixtures/probe-dos-child-suspended/results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE \
    --rust-dos-out fixtures/probe-dos-child-suspended/results-rust-dos-main.txt
```

The logs are `results-win98se-86box.txt`, `results-rust-dos-main.txt`
(main at a4f78dcf0) and `results-rust-dos-branch.txt` (the branch at
526e649bf), with CRLF turned into LF. On the branch `CreateProcessA`
returns at once, and the DOS program starts when the caller first
sleeps. It runs to its end while the caller stands still, so both files
appear together, about 1977 ms after `CreateProcessA` returns.

## Results

- In every case `CreateProcessA` returns before the DOS program has
  run: neither file is there, and the caller's polling sees the first
  appear 93 to 425 ms later. In cases C to F the second appears about
  2 s after the first. The caller goes on running while the DOS
  program runs.
- CREATE_SUSPENDED doesn't hold a DOS program. In cases A, B and C the
  program starts at once all the same. In case A, which goes through
  COMMAND.COM, the exit code is 103h (STILL_ACTIVE) and a wait times
  out while it runs.
- `ResumeThread` of the DOS program's thread gives FFFFFFFFh. It logs
  error 2, which may be left by the probe's earlier `DeleteFileA` calls
  on files that aren't there; the probe doesn't settle which (#4218).
- The process's handle is signaled when the program ends, and its exit
  code is 0, which is also DSPW's own (#4218).
- In case B the second file appears 26 ms after the first. In case A it
  doesn't appear within the 3 s the probe polls before `ResumeThread`,
  and it is there after. The probe doesn't show whether the program was
  held until then or only slow (#4218).

On main, `CreateProcessA` returns only once the DOS program has ended,
after about 2 s, with both files there, and the exit code is 0 before
the wait. `ResumeThread` gives FFFFFFFFh there too.

## Polling: `dospoll.c`

`dospoll.c` (DOSPOLL.EXE, built by `build.cmd` too) starts `DSPW.COM`
seven times with `CreateProcessA` and looks at it as a program that
never blocks would:

| Case | Flags | What it does after `CreateProcessA` |
|------|-------|-------------------------------------|
| G | 20h | GetExitCodeProcess and a wait of 0 ms at once |
| H | 2Ch | the same |
| I | 20h | a loop of GetExitCodeProcess and Sleep(0) |
| J | 20h | a loop of WaitForSingleObject with a timeout of 0 |
| K | 20h | a loop of PeekMessage with PM_REMOVE |
| L | 20h | a loop that looks for the files and calls nothing else |
| M | 20h | the same, while a second thread never blocks |

Each loop runs until it sees the program end (I, J) or its second file
(K, L, M), for up to 10 s, and logs when each file appears and after how
many passes. The log is `C:\DSP\POLL.TXT`. It ran as `DOSSUSP.EXE` did,
with `--put` of `dospoll.exe` and `dspw.com`, `--run
'C:\DSP\DOSPOLL.EXE'` and `--log 'C:\DSP\POLL.TXT'`; the logs are
`results-poll-win98se-86box.txt` and `results-poll-rust-dos-main.txt`
(main at 8a1fed406).

On Windows 98 SE:

- Right after `CreateProcessA`, in cases G and H, the exit code is
  103h (STILL_ACTIVE), a wait of 0 ms times out (102h), and the first
  file isn't there.
- Each loop sees the program run beside it: the first file appears 64
  to 236 ms after the start and the second about 2 s after the start,
  on a later pass, and the loops in I and J see the program end. None
  of them blocks.

On main, `CreateProcessA` returns once the program has ended, so every
loop finds both files and the end on its first pass.

On the branch (`results-poll-rust-dos-branch.txt`, at 526e649bf),
`CreateProcessA` returns at once, and G and H give what Windows 98 SE
gives. In I to M nothing waits, so the program starts a second after
`CreateProcessA` (`START_DELAY` in `src/win32/dosvm.rs`) and runs to
its end. Each loop then finds the files and the end after 2966 ms. K and
M find only file 2, since the whole program ran between two of their
looks.

## A batch file that deletes its creator: `dosself.c`

`dosself.c` (DOSSELF.EXE, built by `build.cmd` too) ends as the setups of
#4154 do. It runs a copy of itself that starts a batch file through
COMMAND.COM with the flags 2Ch, stays busy for a time and ends. The
batch file deletes the copy in a loop until it is gone, and then makes a
file. It ran as the others did, with `--put` of `dosself.exe`, `--run
'C:\DSP\DOSSELF.EXE'` and `--log 'C:\DSP\SELF.TXT'`, and the log is
`results-self-win98se-86box.txt`.

On Windows 98 SE the batch file ends soon after the copy, however long
the copy goes on. Times are from `CreateProcessA`'s return:

| The copy is busy for | It ends after | The batch file ends after |
|----------------------|---------------|---------------------------|
| 0 ms | 1 ms | 432 ms |
| 200 ms | 244 ms | 312 ms |
| 500 ms | 549 ms | 788 ms |
| 1000 ms | 1013 ms | 1028 ms |
| 3000 ms | 3002 ms | 3016 ms |

On main the batch file runs inside `CreateProcessA`, so the copy never
ends and the batch file loops for ever.

On the branch (`results-self-rust-dos-branch.txt`, at 526e649bf) the
copies that are busy for up to 1000 ms end, and each batch file ends
20 ms later. The copy that is busy for 3000 ms never ends: the batch
file starts a second after `CreateProcessA` and loops, as on main. The
log stops there.

## More ways to start and handle a DOS program: `dosmore.c`

`dosmore.c` (DOSMORE.EXE) starts DOS programs in the ways the probes
above left out, and calls on their handles at once. `dspx.asm`
(DSPX.COM) ends with exit code 2Ah, and `dspe.asm` (DSPE.EXE) is
DSPW.COM as an MZ program. The log is `C:\DSP\MORE.TXT`.

| Case | What it does |
|------|--------------|
| N, O, P | flags 20h, 24h and 2Ch: ResumeThread, SuspendThread and ResumeThread at once, after SetLastError(5EEDh) |
| Q, R | DSPX.COM's exit code, started directly and through `COMMAND.COM /C` |
| S | `WinExec` |
| T | `ShellExecuteA` with "open" |
| U | a batch file, `R.BAT`, through `CreateProcessA` |
| V | DSPE.EXE |
| W | at once: GetExitCodeThread, a wait of 0 ms on the thread, WaitForInputIdle(0) |
| X | the same, then TerminateProcess with 7 |
| Y | DeleteFileA of the program right after `CreateProcessA` |
| Z | ExitWindowsEx(EWX_LOGOFF) while the program runs |

It also starts DOSSCR.EXE (below) between Y and Z, when it is there.
It ran in 86Box as the others did, with `--put` of `dosmore.exe`,
`dspw.com`, `dspx.com` and `dspe.exe`, `--run 'C:\DSP\DOSMORE.EXE'` and
`--log 'C:\DSP\MORE.TXT'`. The log is `results-more-win98se-86box.txt`.

On Windows 98 SE:

- ResumeThread gives FFFFFFFFh and leaves the last error as it was
  (5EEDh), whatever the flags. SuspendThread gives 0, and a second
  ResumeThread 1. The program runs either way: in case O, with
  CREATE_SUSPENDED, file 1 is there at once.
- DSPX.COM's exit code is the process's, 2Ah; through COMMAND.COM it
  is 0.
- `WinExec`, `ShellExecuteA` and DSPE.EXE return before the program
  runs, as `CreateProcessA` does: file 1 appears 77 to 115 ms later.
- A batch file runs, but its process is still STILL_ACTIVE 17 s
  later, as its window stays open (#4218).
- At once, GetExitCodeThread gives 103h, a wait of 0 ms on the thread
  times out, and WaitForInputIdle(0) gives 102h (WAIT_TIMEOUT) and
  leaves the last error.
- TerminateProcess gives TRUE, stops the program, which never makes
  file 2, and the process's exit code is 7.
- After every program's end the thread's exit code is FFFFFFFFh.
- When the program's file is deleted right after `CreateProcessA`, the
  deletion succeeds, the program never runs, and its process stays
  STILL_ACTIVE (#4218).
- ExitWindowsEx(EWX_LOGOFF) returns 1 after 2519 ms, once the DOS
  program has ended (#4218).

rust-dos does what cases N to Q, W and X show. In case X the program
had started when TerminateProcess stopped it; in rust-dos it hasn't
started yet, as it starts later, so none of it runs. Cases R, U, Y and
Z are in #4218.

## The screen: `dosscr.c`

`dosscr.c` (DOSSCR.EXE) asks what a DOS program does to a Windows
program that has the screen. It logs its window's messages as they
come, and for each case the screen's mode, whether the window has the
foreground and is minimized, and the DOS program's files, every 100 ms
while the program runs. After the program's end it calls on its
objects, then restores its window with ShowWindow(SW_RESTORE) and
SetForegroundWindow, as a player would from the taskbar, calls on them
again, and then calls Restore or Reset. It calls the COM interfaces
through their tables, with D3D_SDK_VERSION 120 (DirectX 8.0's). Its
EndScene results mean nothing: the compiler called EndScene before
BeginScene. The log is `C:\DSP\SCR.TXT`.

| Case | Flags | The program |
|------|-------|-------------|
| A, B | 20h, 2Ch | DirectDraw, exclusive at 640x480x16, with a primary, a back buffer and a surface in video memory |
| C, D | 20h, 2Ch | a full-screen Direct3D 8 HAL device at 640x480 in R5G6B5 |
| E, F | 20h, 2Ch | a windowed Direct3D 8 device on an 800x600x16 desktop, then ChangeDisplaySettings to 640x480x16 |

It ran with `--put` of `dosscr.exe` and `dspw.com` on Windows 98 SE
with DirectX 8.0a, on the standard machine's S3 card and on a Voodoo3
3000 (`--set Video.gfxcard=voodoo3_3k_pci`, with 3dfx's driver
4.11.01.1151). The logs are `results-scr-win98se-s3-86box.txt` and
`results-scr-win98se-v3-86box.txt`. On the S3, Direct3D 8 has no HAL
device: CreateDevice gives 8876086Ch.

As the DOS program starts, a full-screen DirectDraw program's window
gets WM_NCACTIVATE(0), WM_ACTIVATE(0), WM_DISPLAYCHANGE to 8 bits,
WM_KILLFOCUS, WM_SIZE(SIZE_MINIMIZED) and WM_ACTIVATEAPP(0), in case B
on both cards and in case A on the Voodoo3. (On the S3 the window had
lost the activation before case A started, so that case shows only
the return.) The screen goes to the desktop's mode, the window is
minimized, another window has the foreground, and every surface is
lost (DDERR_SURFACELOST). When the program ends the window gets
WM_QUERYNEWPALETTE, WM_NCACTIVATE and WM_ACTIVATE, both with the
minimized flag, and no WM_ACTIVATEAPP. It stays minimized. After
ShowWindow(SW_RESTORE) the window gets WM_SIZE, WM_SETFOCUS,
WM_ACTIVATE(1), WM_DISPLAYCHANGE to 16 bits and WM_ACTIVATEAPP(1), the
screen is at 640x480x16 again, the surfaces are still lost, and
Restore succeeds. The probe doesn't call Restore while the window is
minimized; there it gives DDERR_WRONGMODE after another window took the
activation (`probe-ddraw-deactivate`), and rust-dos gives the same
here.

A full-screen Direct3D 8 device on the Voodoo3 is lost the same way:
its window is minimized, though it gets no WM_SIZE and no WM_KILLFOCUS,
and TestCooperativeLevel gives D3DERR_DEVICELOST while the program runs
and after, as long as the window is minimized. Present and CopyRects
give D3DERR_DEVICELOST, ValidateDevice gives
D3DERR_DRIVERINTERNALERROR (88760827h), and Clear, GetBackBuffer,
LockRect, CreateImageSurface and GetFrontBuffer succeed. Once the
window is restored the screen is at 640x480x16 again and
TestCooperativeLevel gives D3DERR_DEVICENOTRESET. Reset succeeds, and
every call after it.

A windowed device isn't lost by a DOS program: its window gets
WM_ACTIVATE(0) and WM_ACTIVATEAPP(0), and WM_ACTIVATEAPP(1) when the
program ends, and every call succeeds. After ChangeDisplaySettings
TestCooperativeLevel gives D3DERR_DEVICENOTRESET, Present and
CopyRects D3DERR_DEVICELOST and ValidateDevice 88760827h, until Reset.
GetFrontBuffer gives D3DERR_INVALIDCALL there, as the probe's surface
was made for the earlier screen's size.

rust-dos does what these show, with one step added and these
differences:

- The step: the built-in Windows has no taskbar, so when the DOS
  program ends it restores the minimized window itself
  (`taskbar_restore` in `src/win32/user32/input.rs`), as the player
  would.
- A full-screen Direct3D 8 window is minimized only when a DOS
  program takes the activation; another window's activation, which
  these probes don't show, leaves it where it is. Direct3D 9 devices
  aren't minimized, as no probe here covers them.
- A Direct3D 8 program's window gets WM_SIZE and WM_KILLFOCUS as it is
  minimized, and WM_ACTIVATEAPP(0) has lParam 0 where Windows 98 SE
  gives a thread.
- A program that doesn't look for messages while the DOS program runs,
  as one that waits for it, gets its deactivation and its return
  together when it next looks. The probe always looked every 100 ms.

## Turns: `dosturn.c`

`dosturn.c` (DOSTURN.EXE) asks how a DOS program that a Win32 program
started shares the processor with that program's thread. `dstb.asm`
(DSTB.COM) creates `C:\DSP\<letter>1.TXT`, waits for the BIOS tick
count at 0040:006C to change, and spins for 55 ticks (about 3 s)
reading it, without calling DOS or the BIOS. It counts its passes
through the loop, and each time the count changes it records by how
much and the passes since the last change. Then it writes those records
to `<letter>P.TXT`, creates `<letter>2.TXT` and ends with 0. `dswt.asm`
(DSWT.COM) looks for `C:\DSP\GO.TXT` with INT 21h AH=4Eh once a tick;
when it finds it, it creates `DONE.TXT` and ends with 2Ah, and after
273 ticks (about 15 s) without it, it ends with 1. Times are counted
with QueryPerformanceCounter from `CreateProcessA`'s return. The log
is `C:\DSP\TURN.TXT`.

| Case | The DOS program | What the Win32 thread does |
|------|-----------------|----------------------------|
| B | DSTB.COM | waits for the process |
| T | DSTB.COM | spins on QueryPerformanceCounter and records each gap of more than 1 ms between two reads, and the runs between them |
| U | DSTB.COM | calls Sleep(10) in a loop and records how long each took |
| S | DSTB.COM | case T again, after U |
| W | DSWT.COM | sleeps 500 ms, creates GO.TXT, polls for DONE.TXT every 10 ms for up to 10 s, then waits up to 10 s |

In T and S the thread looks for the files every 5 ms or so, and a look
that took more than 1 ms counts as a gap. About 300 ms in, it logs the
foreground window's class and title and the screen's mode from
EnumDisplaySettings, once; that look is counted neither as a gap nor
in a run. DSTB's full speed here is the most passes it made in one
tick in case B, of the ticks with at most 1.5 times the median: a tick
with more is one whose change came late and held two ticks' time. The
probe logs each case's passes per tick over that, and leaves the
changes of the tick count by other than one out of the per-tick
figures (min, median, max). The average passes a tick it logs for a
case are over all its changes, odd ones included, so a case with odd
changes reads lower there than its one-tick changes show.

It ran as the others did, with `--put` of `dosturn.exe`, `dstb.com`
and `dswt.com`, `--run 'C:\DSP\DOSTURN.EXE'` and `--log
'C:\DSP\TURN.TXT'`, in 86Box and then on rust-dos with `--no-86box`.
The logs are `results-turn-win98se-86box.txt` and
`results-turn-rust-dos-main.txt` (main at 774accb3b).

`results-turn-rust-dos-branch.txt` is the same probe on the built-in
Windows 98 SE of the change that adds the turns (#4475, at 17650b871):
in T and S the thread runs a median 20.0 ms and is stopped a median
100.0 ms; a Sleep(10) in U takes a median 20.0 ms (13.8 to 20.0 ms);
and in W the DOS program finds GO.TXT and ends with 2Ah at 550 ms.

On Windows 98 SE:

- About 300 ms in, the foreground window has the class `tty` (WinOldAp's)
  and the title `DSTB`, and the screen mode Windows reports stays at
  640x480 in 8 bits. That fits a DOS program in a window, but a
  full-screen one may read the same, so it doesn't settle which.
- The DOS program and the thread take turns, and the DOS program gets
  most of the time. The thread ran for about 20 ms at a time (median
  19.9 ms in both T and S, never more than 37 ms), and was then stopped
  for 5 to 495 ms (median 60 ms in T, 30 ms in S). In T it didn't run
  for 2537 ms of 3142, and in S for 2798 ms of 3163.
- DSTB made 84% of B's fastest tick's passes a tick in T and 93% in S,
  close to the thread's lost share (81% and 88%). Its full speed is
  9.43 million passes a tick in case B; in T, U and S the most in a
  tick is 9.61 million.
- While the thread sleeps 10 ms at a time (case U), each Sleep(10)
  takes 11 to 145 ms (median 19.9 ms), and DSTB's one-tick changes
  average its full speed (87% over all its changes, with its +11).
  No run shows how long a Sleep(10) takes with no DOS program.
- When the thread only waits (case B), DSTB averages 8.27 million
  passes over its one-tick changes (68% of full speed over all of
  them, odd ones included), with ticks as low as 1.7 million: something
  else of Windows runs too.
- The tick count the DOS program sees doesn't always go up by one: in
  B it changed by +9, -4, -2, +3, +5, +2, +2 and +3, and in U by -2
  and +11. Some came after about a tick's worth of passes and some
  after less, so whether the count was set or late isn't known; those
  ticks are left out of the per-tick figures.
- The second file appeared 2.6 to 3.1 s after the first in T, U and
  S, and the wait for the process ended 0.45 to 0.74 s after it.
- In case W the DOS program finds GO.TXT 51 ms after the thread made
  it, at 546 ms, and ends with 2Ah. The wait gives 0 at 611 ms.
- An earlier run of the first version of the probe, which had no case
  B, once saw its first DSTB's second file only 73 ms after the first.
  The runs since haven't shown it again, and the probe doesn't show
  why.

On main, `CreateProcessA` returns once the DOS program has ended, after
about 3070 ms in B, T, U and S, with both files there, so the thread
never sees a gap and never runs while the program does. DSTB's passes
a tick vary from case to case there with the host's speed, so their
ratios say nothing about sharing. There is no foreground window, and
the screen is 640x480 in 32 bits. In case W the DOS program runs inside
`CreateProcessA`, never finds GO.TXT, gives up and ends with 1, and
`CreateProcessA` returns after 14989 ms. GO.TXT is made after that, and
DONE.TXT never appears.

## Ending a DOS program early, and its creator's end: `dosend.c`

`dosend.c` (DOSEND.EXE, built by `build.cmd` too) is for #4169 and
#4170. Its DOS child is `DSTO.COM` (`dsto.asm`): it writes the AX that
INT 2Fh AX=1600h gives into `C:\DSP\<case>1.TXT`, makes
`<case>3.TXT` with "OPEN" in it and keeps it open, waits 36 timer
ticks, makes `<case>2.TXT`, closes the third and ends with 3.

| Case | What it does |
|------|--------------|
| AA, AF | TerminateProcess(12345h) of `DSTO.COM` once its first file is there, and again with 777h |
| AB | the same with `COMMAND.COM /C DSTO.COM` |
| AE | the same with `DSPW.COM`, which keeps no file open |
| AG | the same with `COMMAND.COM /C DSPW.COM` |
| AC | TerminateProcess(12345h) of `DSTO.COM` once it has ended |
| AD | a copy of the probe starts `DSTO.COM` and ends at once; the probe watches for its files |
| AH | TerminateProcess(12345h) of a Win32 process, a copy of the probe that ends at once with 5, once it has ended |

Each case logs the process's and the thread's wait of 0 ms and exit
codes before TerminateProcess, at once after it and 100 ms later,
whether a window of the class `tty` (the DOS box's) is there, whether
the second file appears within 4 s, and whether the third opens with
no sharing. It ran as the others did, with `--put` of `dosend.exe`,
`dsto.com` and `dspw.com`, `--run 'C:\DSP\DOSEND.EXE'` and `--log
'C:\DSP\END.TXT'`, three times. The first two runs used earlier builds
of `dosend.c`: `results-end-win98se-86box.txt` without cases AE to AH
and with other words in its log, and `results-end2-win98se-86box.txt`
without case AH and with the test of `DSTO.COM`'s name on its fourth
letter, which is never T, so that it waited for the first file alone
before the 200 ms pause. The third file was there all the same, as its 4
bytes show. `results-end3-win98se-86box.txt` is from this source.

On Windows 98 SE:

- TerminateProcess gives TRUE, with the last error left as it was, for
  a DOS program that runs, a second time, and for a process that has
  ended, a DOS program (AC) or a Win32 program (AH), whose exit code
  stays.
- The process's exit code is the code given, whole (12345h), at once,
  and stays so after the second call; the thread's is FFFFFFFFh.
- The program stops in cases AB, AE, AF and AG of every run: the
  second file never appears. In AB and AF the third opens with no
  sharing afterwards; the probe doesn't open it while the program
  holds it, so it doesn't show whether Windows would refuse that. With
  COMMAND.COM /C the program that COMMAND.COM started stops too. Whether the wait is signaled at once
  varies from run to run: in AE it was at once in the second run and
  later in the third, and in AB, AF and AG it came within 100 ms or
  later, before the program's own end would have come.
- In case AA, the first DOS program of each run, the program went on
  in all three runs: the process was signaled at once and the window
  went, but the second file appeared, 0.8 to 1.1 s after the first was
  seen, about a second sooner than the program's 36 ticks would have
  ended (1.9 to 2.1 s in AC and AD). The probe doesn't show why, or
  whether the wait was cut short or the clock jumped; AF, the same case
  later in the run, stopped (#4218).
- A DOS program whose creator has ended goes on to its end (AD), and
  INT 2Fh AX=1600h gives it 0A04h, as it does to the others.

On rust-dos's built-in Windows 98 SE, `results-end-rust-dos-branch.txt`
(the branch of #4519 at 8abcbf159, `--no-86box`), every case gives what
Windows 98 SE gives in AB and AE to AG: TRUE twice, the exit code
12345h at once, the program stopped, the COMMAND.COM case included,
its third file opening with no sharing afterwards, and the process
signaled at once. AA stops too, which rests on the other cases, not on
AA's own result. AC, AD and AH match. There is no window of the class `tty`, since
the built-in Windows shows a DOS program full screen without one.
