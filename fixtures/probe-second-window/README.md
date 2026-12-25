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
- It works between two threads of one program too: the foreground goes to
  the first thread's window, and the second thread's next one comes in front
  (`e`).
- It is gone once the program has put the third program's window in front
  itself: its own next window stays behind (`nz0`, `sz0`).
- A window that the setup shows for the program (`w`) comes in front once
  the program looks at its messages, but not while the third program is in
  front (`t`). That doesn't use the one time up: the third window of `uw0`
  and `uy0`, which the program shows itself after another click in the
  setup, comes in front.
- A window whose owner is the setup's window, which is in front (steps `p`
  and `r`), comes in front in all cases, `b`, `x` and `m` included. The
  program's thread shares the setup's input queue from the time it makes
  the window: GetActiveWindow and GetFocus give it the setup's window
  before the program activates its own (`sr0`, `hr0`, `br0`, `xr0`, `ur0`
  and `mr0`, `made`) and after a click in the setup (`up0` and `ur0`). So
  the third window of those two, which has no owner, comes in front too.

## What rust-dos does

`results-rust-dos.txt` is from a build with the rule, and
`results-rust-dos-main.txt` from main at 08fe71741, without it. On main 35
of the 110 cases are the same in every step and 52 end the same. With the
rule 63 are the same in every step and 80 end the same.

In 17 cases only a step in between differs:

- The program doesn't share the setup's input queue, so GetActiveWindow and
  GetFocus give it no window.
- A window without activation is on top before the program has looked at its
  messages.
- Between two threads (`e`) GetForegroundWindow gives no window until the
  first thread has looked at its messages.

In the remaining 30 the last state differs too. They are the ones where
Windows 98 SE keeps the program's window behind: `b`, `x`, `m` and the third
window of `u`, with every way to open the window but the two with an owner
(`p`, `r`) and the setup's own (`w`), and `nz0` and `sz0`. rust-dos lets the
window come in front, or leaves it on top without the foreground (#5140).
