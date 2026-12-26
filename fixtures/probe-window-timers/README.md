# When a window timer's WM_TIMER comes

Mayday: Conflict Earth draws in the handler of a timer of 40 ms, and moves
its game on when PeekMessage finds nothing. How often does the message of a
SetTimer timer come on Windows 98 SE, and when does its first one?

- `wmtimer.c` sets a timer with each of 24 periods from 0 to 1000 ms and
  logs when its messages come: to a loop of GetMessage, to one of
  PeekMessage, after timeBeginPeriod(1), and with a handler that works for 5
  to 100 ms.
- `tmphase.c` sets a timer 1 to 49 ms after another one's message, sets one
  again from its own handler, leaves one alone for 300 ms, and looks at
  GetTickCount.
- `tmmore.c` sets timers in steps of 1 ms after another one's message, with
  and without timeBeginPeriod(1), times WM_MOUSEHOVER, and times the frames
  of SHELL32's clips in an animation control with and without ACS_TIMER.
- `tmtie.c` leaves timers of 100 to 250 ms alone, waits for timers in
  MsgWaitForMultipleObjects, with and without a handle and WAITALL, sets two
  and three timers that come due at the same ticks, and logs GetTickCount's
  steps.
- `tmagain.c` sets one of three such timers again, and has timers of two
  windows and of none.
- `tmseen.c` takes one message for each MsgWaitForMultipleObjects while two
  timers are due, leaves a timer's message waiting, sets new timers where
  others were killed, and has another thread set the event that a WAITALL
  waits for.

Build them with OpenWatcom:

    wcl386 -bt=nt -l=nt_win wmtimer.c user32.lib gdi32.lib winmm.lib
    wcl386 -bt=nt -l=nt_win tmphase.c user32.lib gdi32.lib
    wcl386 -bt=nt -l=nt_win tmmore.c user32.lib gdi32.lib winmm.lib comctl32.lib
    wcl386 -bt=nt -l=nt_win tmtie.c user32.lib gdi32.lib
    wcl386 -bt=nt -l=nt_win tmagain.c user32.lib gdi32.lib
    wcl386 -bm -bt=nt -l=nt_win tmseen.c user32.lib gdi32.lib

rust-dos's timers do as these logs show with `window_timers=win98`, but
for what the list says. With `fast`, the default, each one comes at its own
period.

The logs `results-*-win98se-86box.txt` are from Windows 98 SE in 86Box:

- The messages come at ticks 55 ms apart. A period is rounded up to whole
  ticks: 1 to 55 ms give 55, 56 to 110 give 110, 1000 give 1045.
  timeBeginPeriod(1) and a TIMERPROC don't change the periods.
- The first one comes at the first tick at which the period has passed since
  SetTimer. The time of SetTimer counts in GetTickCount's steps, which are 5
  ms there: a timer of 40 ms set up to 19.5 ms after a tick comes at the
  next one, and one set 20.5 ms after it a tick later. After
  timeBeginPeriod(1) the steps are 1 ms, and the last such moment is 15.5
  ms; for a timer of 100 ms it is 10.5 ms. Another Windows 98 SE image had
  steps of 1 ms without being asked (`../probe-tick-steps`). rust-dos's
  GetTickCount always moves on by 1 ms (#3704), so its timers go by the
  steps of 1 ms.
- The periods go on at the ticks whatever the handler does. With 40 ms asked
  for, a handler that works 52 ms leaves the loop time in which PeekMessage
  finds nothing, and one of 60 ms leaves none. Periods that pass while a
  message waits give no message of their own. Longer periods do the same: a
  timer of 100 ms whose third message was due at 330 ms and taken at 450
  gives the next at 550.
- MsgWaitForMultipleObjects returns at the tick at which a timer is due, to
  the 0.1 ms the log shows, with no handles, with an event that isn't set,
  and with WAITALL and an event that is, or that another thread sets before
  the timer is due. With WAITALL and an event that isn't set it goes on to
  its time-out, and when the event is set after the timer was due it returns
  then. While the other thread works on, the return waits for the next
  switch of threads.
- Of the timers due at a look, the one set last comes first, whatever its
  period and whichever was due before. With a handler of 60 ms and a timer
  of 40 ms set last, the messages of the others never come. Timers of other
  windows and of none are in the same order. One that is set again keeps
  its place, and a new one takes the first place that a killed one left,
  whichever was killed first: with 1, 2 and 3 set, 1 killed and 4 set, 3
  comes first and 4 last.
- A message left waiting ends MsgWaitForMultipleObjects and WaitMessage
  again at its timer's next period, 220 ms later for a timer of 220 ms, and
  GetQueueStatus then has QS_TIMER as new again. On Windows 95 this comes
  sooner, at ticks without a pattern that the logs show; rust-dos does as
  Windows 98 SE does for both.
- WM_MOUSEHOVER comes at the ticks too: with a hover time of 100 ms, 110 ms
  after the last tick when asked for 1 or 10 ms after it, and 165 ms after
  it when asked for 19 to 46 ms after it.
- An animation control with ACS_TIMER plays its clips at the ticks: 110 ms a
  frame on average for one of 83 ms and those of 100 ms, 165 ms for one of
  143, 220 ms for those of 167 and 200. Without ACS_TIMER, where it plays on
  a thread of its own, the clip of 83 ms takes 97 ms on average, less than
  two ticks. So the thread doesn't wait for the ticks, but it doesn't keep
  the clip's pace either: a frame takes 14 to 23 ms more than the clip asks
  for, on average over each clip. That may be the time the drawing takes, or
  the probe's own loop, which reads the picture all the time and sees each
  frame up to 13 ms late. These averages leave out the first time of each
  row and the gaps of two frames or more, where the picture didn't change.

The first rows of the first two logs (period 0, and period 1 set 1 to 13 ms
after a tick) are from while Windows was still busy starting the program,
and are uneven. One more row doesn't fit: the first timer after
timeBeginPeriod(1), of 10 ms, first came after 85.6 ms, where the rule gives
55 ms or less for any moment up to 45 ms after a tick. `tmmore.c`'s first
three rows, of period 1 set 40 to 42 ms after a tick, are uneven in the same
way.

The ticks aren't at multiples of 55 of GetTickCount. In two boots of
`../probe-boot-ticks`, WM_TIMER came at 13698 and at 13939 ms, 3 and 24 ms
after one. The caret's timer of 500 ms, a system timer, comes every 550 ms
too (`../probe-caret-blink`).

`results-*-win95-86box.txt` are the logs of all but `tmmore.c` on
Windows 95 (OSR 2.5) on the same machine, the one of `tools/guest_probe.py`
with a Voodoo3. The rule is the same: 1 to 55 ms give a tick, 56 to 110 give
two, 250 give five and 1000 give 19. A period goes on from when the message
was due, message waits end at the tick, and the timer set last comes first,
as there. What differs:

- The ticks are 54.9 ms apart, as the PC's timer interrupts are, where
  Windows 98 SE's are 55.0 apart. rust-dos has 55 for every version, 0.1 %
  more.
- GetTickCount moves on in steps of about 14 ms, and the time of SetTimer
  counts in them: a timer of 40 ms set 26 ms after a tick still comes at the
  next one, and one set 32 ms after it a tick later.
- Now and then a tick is left out or late, so the averages of some rows are
  a few ms higher, and a timer that others keep back gets a message.

A 16-bit program's timers come at the same ticks on both systems
(`../probe-win16-ticks`, `timers.c`).
