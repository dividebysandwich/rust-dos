# Where in a millisecond Windows' timers come

Bad Mojo (1996) plays its films with QuickTime for Windows. A film ends
only when QuickTime's work, which it starts with a `timeSetEvent` timer of
35 ms and a posted message, finds another message waiting. That is the
`WM_TIMER` of the game's own timer of 50 ms, so the two have to come at
once. On the built-in Windows they never did in most runs. At which
moments do the two kinds of timer come on a real Windows, and how often is
one message waiting when the other is taken?

`phase.c` is one source for a Win16 and a Win32 program:

- `one shot`: a one-shot timer set 100, 500 or 850 us after timeGetTime
  moved on, six times. `A/B` is the time in microseconds from that step to
  the call, and from the call to the step that the program saw next.
- `timeGetTime in the call less the one before setting it`: 12 one-shot
  timers, set 0 to 880 us after a step.
- `periodic`: a periodic timer's first call and the steps to the next 23.
- `WM_TIMER`: the steps between the messages of a SetTimer timer, and the
  time from each to timeGetTime's next step.
- `timer P, chain D, work W`: for 8 s, a SetTimer timer of P ms and, as
  QuickTime does, a one-shot timer of D ms whose call posts a message; the
  program takes it, works for W us, looks for another message with
  PeekMessage and PM_NOREMOVE, and sets the next one-shot timer. The line
  says how often one was waiting, and `n:113` that it was a WM_TIMER at the
  nth.

`build.sh` builds `PHASE16.EXE` with Open Watcom, and `build.cmd`
`PHASE32.EXE` with MSVC 2019. They write `C:\PRB\PHASE16.TXT` and
`C:\PRB\PHASE32.TXT`, or `C:\PHASE.TXT` without a folder `C:\PRB`. The
time is the PC's timer chip's, from VTD's service for the Win16 program
and QueryPerformanceCounter for the Win32 one. The built-in Windows has no
such service, so there the Win16 program counts whole milliseconds.

## Where they ran

- `phase16-win98se-86box.txt` and `phase32-win98se-86box.txt`: Windows 98
  SE (4.10.2222) in 86Box 6.0, on the standard machine of
  `tools/guest_probe.py`.
- `phase16-wfw311-486-trio64.txt`: Windows for Workgroups 3.11 (English
  OEM) on MS-DOS 6.22 in 86Box 6.0, the 486DX2-66 of
  `../probe-win16-ticks`, run by `../probe-gdi-upload/run_board.py` with
  the depth 0 and `PROBE_LOG=PHASE.TXT`.
- `phase32-rust-dos-branch.txt`: the built-in Windows 98 SE of the branch
  that added this probe, with its default `window_timers=fast`. The probe
  waits in a loop that calls nothing, and there a one-shot timer's call
  comes only at the end of the program's turn, 18 ms after a step for a
  delay of 10 (#5449). The periodic timers and the test
  `a_multimedia_timer_comes_as_a_millisecond_ends`, whose program sleeps,
  show the place: 0.13 ms before a step.

## Results

After `timeBeginPeriod(1)`:

- **In a timeSetEvent call, timeGetTime has moved on by the delay** (1, 10
  and 35 ms), on both systems, in both kinds of program and wherever in
  its millisecond the timer was set. One reading of the 60 on Windows 98
  SE was 3 instead of 1.
- **On Windows for Workgroups 3.11 the call comes as that millisecond
  starts**: 10.02 ms after a step for a delay of 10 ms.
- **On Windows 98 SE it comes as that millisecond ends**, 0.12 or 0.13 ms
  before timeGetTime's next step: 10.87 or 10.88 ms after a step. A few
  calls came some milliseconds late.
- A periodic timer keeps its period on both, whatever its first call
  waited for.

Without it:

- Windows 98 SE looks at its timers every 5 ms: a delay of 10 ms, set just
  after a step, takes 14, one of 35 takes 39, and a periodic timer of 1 ms
  makes five calls at once every 5 ms.
- On 3.11 a timer with the resolution 1 comes some 0.1 to 0.3 ms from the
  start of the millisecond, and one of 10 ms with the resolution 0 or 10
  takes 18.
- rust-dos's clocks always move on by 1 ms (`../probe-tick-steps`, #3704),
  so its timers always go by the milliseconds of `timeBeginPeriod(1)`.

Window timers:

- **WM_TIMER comes at ticks**, 55 ms apart on Windows 98 SE, 0.06 to 0.08
  ms before timeGetTime's step. On 3.11 the ticks are 54.925 ms apart
  (`../probe-win16-ticks`). The log's steps of 54.00 ms there are the
  clock's fault: VTD's and timeGetTime lose some 0.9 ms a tick while no
  multimedia timer runs, as the 146 timers in 8 s show.
- **A WM_TIMER is often waiting when the message that a multimedia
  timer's call posted is taken**, in the 16-bit program: with a timer of
  50 ms and a chain of 35, 22 times in 8 s on Windows 98 SE and 4 times
  on 3.11. So the call is made before the program can take a WM_TIMER due
  with it.
- That depends on the two periods. After `timeBeginPeriod(1)`, which
  QuickTime asks for in Bad Mojo, the chain of 35 ms and Windows 98 SE's
  ticks of 55 meet only when they start a multiple of 5 ms apart, and in
  the run here they never did in 8 s. On 3.11 the ticks of 54.925 ms move
  against the milliseconds, so the two met 3 times. That is why the game
  fix `bad-mojo-win31-ticks` gives the game 3.11's ticks.
- The 32-bit program's chains show nothing on Windows 98 SE ("0 taken"):
  PostMessage succeeded in the timer's function, but the program never
  got the message. Why isn't known, so nothing here shows the order of a
  call and a WM_TIMER in a 32-bit program. Event timers weren't tried.
