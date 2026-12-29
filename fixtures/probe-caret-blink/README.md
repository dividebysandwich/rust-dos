# When Windows inverts the caret

On rust-dos the caret never blinked (#5099): an edit field's stayed on the
screen as it was drawn. `caret.c` logs when Windows inverts it. A second
thread watches a pixel under the caret. The log has the time of each change,
in milliseconds since ShowCaret, and the messages that the loop took:

- in loops with GetMessage, PeekMessage, Sleep, no calls at all and
  MsgWaitForMultipleObjects;
- with SetCaretPos to the same and to another place, HideCaret, ShowCaret
  and a second CreateCaret at several times, and with the window painted,
  disabled or without the focus;
- with SetCaretBlinkTime of 200, 1000, 1, 0 and FFFFFFFFh ms;
- after DestroyCaret.

A line has up to 40 changes. The probe also logs GetCaretPos after
CreateCaret and DestroyCaret.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the standard
machine of `docs/guest-probes.md`.

- The blinks are messages 118h (WM_SYSTIMER) for the caret's window in its
  thread's queue, with wParam FFFFh and an lParam that isn't 0.
  DispatchMessage inverts the caret and returns 1, and the window
  procedure isn't called. A message 118h with an lParam of 0 goes to the
  window procedure and leaves the caret. In a thread that takes no messages,
  leaves them in the queue or doesn't dispatch them, the caret stays.
- GetCaretBlinkTime is 500. As with the other timers of Windows 98, the
  messages come at the PC's timer ticks, here 550 ms apart.
- CreateCaret starts the time. The caret is there at first, and is away
  after the first blink. It is where the last caret was, also one that was
  destroyed or in another window.
- SetCaretPos to another place shows the caret and starts the time again.
  To the same place it does nothing.
- HideCaret and ShowCaret leave the blinking as it is: a caret that is
  hidden goes on blinking unseen, and ShowCaret shows it only if it isn't
  away then. Painting the window, disabling it and taking the focus from it
  change nothing either.
- SetCaretBlinkTime returns 1, also for 0, and starts the time again. It
  keeps 16 bits: GetCaretBlinkTime gives 34464 after 100000 and 65535 after
  FFFFFFFFh, with which the caret didn't blink in the 2.5 seconds logged.
  With 1 or 0 the messages come at every tick.

## What rust-dos does

`results-rust-dos.txt` is from the branch that fixes #5099. The caret goes
and comes in the same cases as on Windows 98 SE. Still different:

- In that log the messages come 500 ms apart, and 10 ms apart for a time
  of 0 or 1, so there are more of them in the same time, of the probe's
  own timer (113h) too. With `window_timers=win98` rust-dos's timers come
  at ticks 55 ms apart, as Windows 98's do (`../probe-window-timers`).
- The mouse's messages (200h) and 1Dh came on Windows alone.

On main the caret never blinks, GetCaretBlinkTime gives 530, and CreateCaret
puts the caret at (0, 0).

## Running it

`build.cmd` builds `CARET.EXE` in an x86 Visual Studio developer prompt.
Run it with `tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\CARET.EXE`, read `C:\PRB\CARET.TXT` and wait for `done`.
