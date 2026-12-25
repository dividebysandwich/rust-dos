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

- After the window in front was destroyed or hidden (inputs `s`, `h` and
  `A`, where SetWindowPos hides it),
  the program's next window comes in front, even though the setup got a
  click in between. SetFocus, SetActiveWindow, SetForegroundWindow,
  ShowWindow and WS_VISIBLE all do it. So it does after a click in a third
  program (`t`), and 16 seconds after the click (`W`).
- It doesn't after the window in front was minimized (`m`), nor if the
  click in the setup came before the first window closed (`b`), nor if the
  program had no first window (`x`). A dialog or a message box that the
  setup's window owns and that ends gives nothing either (`d`, `i`).
- It works once: after another click in the setup, a third window stays
  behind it (`u`). A click in another window of the thread uses it up too
  (`P`).
- It works between two threads of one program too: the foreground goes to
  the first thread's window, and the second thread's next one comes in front
  (`e`), also after a click in the first one's window then (`E`), but not
  after one before its window closed (`F`).
- It belongs to the thread whose window closed. Another thread of the
  program gets nothing from it, whether the first one goes on, ends, or has
  its input joined (`G`, `H`, `J`, `L`). The thread whose window closed
  keeps it while it is joined to another one, and after (`y`, `z`).
- A minimized window that is then destroyed doesn't give it (`N`), and nor
  does a window that goes while another window of the thread takes its place:
  a message box (`I`), or one that is destroyed (`l`), hidden (`j`) or owned
  by that other window (`q`).
- It is gone once the program has put the third program's window in front
  itself: its own next window stays behind (`nz0`, `sz0`).
- A window that the setup shows for the program (`w`) comes in front once
  the program looks at its messages, but not while the third program is in
  front (`t`). That gives the thread one more: the third window of `uw0`
  and `uy0`, which the program shows itself after another click in the
  setup, comes in front, and so does that of `Xy0`, where no window had
  closed. SetWindowPos by the setup gives it too, whether it shows the
  window or raises one that shows already (`X2`, `X3`). SetForegroundWindow
  by the setup brings the window in front and gives none (`XH0`), and uses
  none up (`uH0`).
- SetWindowPos and BringWindowToTop bring the window in front where
  ShowWindow does, and not where it doesn't (`S`, `M`, `U`).
- A window whose owner is the setup's window, which is in front (steps `p`
  and `r`), comes in front in all cases, `b`, `x` and `m` included. The
  program's thread shares the setup's input queue from the time it makes
  the window: GetActiveWindow and GetFocus give it the setup's window
  before the program activates its own (`sr0`, `hr0`, `br0`, `xr0`, `ur0`
  and `mr0`, `made`) and after a click in the setup (`up0` and `ur0`). So
  the third window of those two, which has no owner, comes in front too.
  The setup's own windows come in front too when it activates them while the
  program's window is (step `6`).
  It is so with the setup's window disabled, behind another of its windows,
  or as the owner's owner (`D`, `B`, `O`), and not with an owner that isn't
  in front (`Yr0`, `YF0`).

## What rust-dos does

`results-rust-dos.txt` is from a build with the rule, and
`results-rust-dos-main.txt` from main at 08fe71741, without it. On main 50
of the 178 cases are the same in every step and 74 end the same. With the
rule 85 are the same in every step and 118 end the same, and none is worse.

In 33 cases only a step in between differs:

- The program doesn't share the setup's input queue, so GetActiveWindow and
  GetFocus give it no window.
- A window without activation is on top before the program has looked at its
  messages.
- Between two threads (`e`) GetForegroundWindow gives no window until the
  first thread has looked at its messages. On Windows such a step gives the
  window in some runs and none in others.

In the remaining 60 the last state differs too. In 58 of them Windows 98 SE
keeps the program's window behind. rust-dos lets it come in front (30) or
leaves it on top without the foreground (28), as on main (#5140). In the
other two (step `6`) the setup has no active window, for the first reason
above.
