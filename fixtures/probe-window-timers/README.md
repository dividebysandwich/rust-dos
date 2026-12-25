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

Build them with OpenWatcom:

    wcl386 -bt=nt -l=nt_win wmtimer.c user32.lib gdi32.lib winmm.lib
    wcl386 -bt=nt -l=nt_win tmphase.c user32.lib gdi32.lib

The logs `results-*-win98se-86box.txt` are from Windows 98 SE in 86Box:

- The messages come at ticks 55 ms apart. A period is rounded up to whole
  ticks: 1 to 55 ms give 55, 56 to 110 give 110, 1000 give 1045.
  timeBeginPeriod(1) and a TIMERPROC don't change the periods.
- The first one comes at the first tick at which the period has passed since
  SetTimer. The time of SetTimer counts in GetTickCount's steps, which are 5
  ms there: a timer of 40 ms set 19 ms after a tick comes 36 ms later, and
  one set 25 ms after it 85 ms later.
- The periods go on at the ticks whatever the handler does. With 40 ms asked
  for, a handler that works 52 ms leaves the loop time in which PeekMessage
  finds nothing, and one of 60 ms leaves none. Periods that pass while a
  message waits give no message of their own.

The first rows of both logs (period 0, and period 1 set 1 to 13 ms after a
tick) are from while Windows was still busy starting the program, and are
uneven. One more row doesn't fit: the first timer after timeBeginPeriod(1),
of 10 ms, first came after 85.6 ms, where the rule gives 55 ms or less for
any moment up to 45 ms after a tick. The other two timers with that period
were set at a tick, so whether it changes the 5 ms steps isn't known.

The ticks aren't at multiples of 55 of GetTickCount. In two boots of
`../probe-boot-ticks`, WM_TIMER came at 13698 and at 13939 ms, 3 and 24 ms
after one. The caret's timer of 500 ms, a system timer, comes every 550 ms
too (`../probe-caret-blink`). Windows 95 wasn't tried.
