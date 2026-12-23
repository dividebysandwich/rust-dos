# A program's second window, after its first one closed

`second.c` asks which window Windows puts in front when a program that a
setup started closes its first window, which gives the foreground back to
the setup, and then opens a second one. F1 Championship Season 2000's
setup, which fills the screen, does this with its registration program,
whose form stayed behind it.

The comment at the start of `second.c` explains the cases' names. For each
case the log gives the foreground, active and focused window and the one on
top, after each step.

`build.cmd` builds it in an x86 Visual Studio developer prompt. Run it with
`tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\SECOND.EXE`, read `C:\PRB\SECOND.TXT` and wait for `done`.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box:

- After the window in front was destroyed or hidden (inputs `s` and `h`),
  the program's next window comes in front, even though the setup got a
  click in between. SetFocus, SetActiveWindow, SetForegroundWindow,
  ShowWindow and WS_VISIBLE all do it. So it does after a click in a third
  program (`t`).
- It doesn't after the window in front was minimized (`m`), nor if the
  click in the setup came before the first window closed (`b`), nor if the
  program had no first window (`x`).
- It works once: after another click in the setup, a third window stays
  behind it (`u`).
- A window whose owner is the setup's window, which is in front (steps `p`
  and `r`), comes in front in all cases, `b`, `x` and `m` included.
- A window that the setup shows for the program (`w`) comes in front once
  the program looks at its messages, but not while the third program is in
  front (`t`).

## What rust-dos does

@RD@
