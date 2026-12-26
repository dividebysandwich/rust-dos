# COMCTL32's subclassing below a program's procedure

A tooltip subclasses its tool's window (TTF_SUBCLASS), an up-down control
its buddy, and a list view and a tree view the edit control of a label.
`tipsub.c` shows what Windows 98 SE does when the program puts a procedure
of its own over COMCTL32's, and COMCTL32 is then asked again.

LEGO Creator: Knights' Kingdom needs it: a control of its first screen adds
a tool to a tooltip, MFC puts its procedure over the window, and the next
tool subclassed the window once more. The two procedures called each other
until the stack was gone.

A step logs whose procedure GetWindowLong gives, which of the program's
procedures a message reaches (A is the one put over the window's own, W),
and then:

- for tooltips, whether each has a current tool (TTM_GETCURRENTTOOL) after
  the mouse moved onto the tool, or -1 for one that is gone, and in some
  cases the flags that its messages give;
- for up-down controls, their positions after the buddy got the up key, and
  whether W got the key (k);
- for a label, whether A gets WM_DESTROY (D) and WM_NCDESTROY (N).

"And then procedure" says that GetWindowLong gives another procedure once
the step's messages are through. After the cases of the chain come a tool's
text and its flags, when a tool is the current one, a tip that shows while
its tool changes, and whose procedure a window has as it goes.

A stops passing messages on when it is nested 20 times. The cases in which
the program puts COMCTL32's procedure back itself run in processes of their
own, as they may not come back.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the standard
machine of `docs/guest-probes.md`.

- COMCTL32 takes a place in the window's chain once. With A over it, more
  tools, another tooltip or the same buddy again change nothing in the
  chain.
- Tooltips and up-down controls have that place together: a buddy that
  joins a window below A with a tool comes in below A.
- It leaves the chain when the last tool or tooltip goes, or a control
  takes another buddy, if its procedure is the window's then. With A over
  it, it stays below A and passes the messages on, and leaves with the first
  message after A is gone.
- It counts the tools with TTF_SUBCLASS that a tooltip has added and
  deleted for a window. Adding a tool twice takes two deletions.
- Every tooltip with a tool of the window gets the mouse's messages.
- All up-down controls of a buddy have one entry. The last one to take the
  buddy gets the keys. When any of them takes another buddy, the window's
  own procedure is back, and none gets keys.
- A control that is destroyed leaves the entry: COMCTL32's procedure stays.
  If it was the one that got the keys, the up key goes nowhere then, neither
  to the other control nor to W.
- A over the edit control of a label gets WM_DESTROY and WM_NCDESTROY, also
  when the program refuses the edit or destroys the view.
- TTM_GETCURRENTTOOL gives the tool that the mouse is on at once, before
  its tip shows, and also after a button or the end of the tip's time.
  TTM_POP takes it away with a tip that shows, which comes back within a
  second, and not without one. TTM_ACTIVATE with FALSE takes it away until
  the mouse moves on the tool of an active tooltip.
- Of two tools in one place the newer one is there for the mouse and for
  TTM_HITTEST, be it a rectangle or a whole window.
- The flags given for a tool whose text is a string have 200h set.
  TTM_HITTEST gives 0 for one whose text is a resource or a callback, also
  with a place for the text and in its W message. TTM_GETTOOLINFO gives 0
  for a structure of a later COMCTL32's (48 bytes). The A message fills in
  its flags and rectangle, and the W message nothing.
- TTM_SETTOOLINFO changes the flags that TTM_GETTOOLINFO gives, and nothing
  in the chain. A tool that loses TTF_SUBCLASS goes on getting the mouse's
  messages, also of a window whose tool was then deleted, which COMCTL32
  doesn't leave. One that gets TTF_SUBCLASS gets none, but its deletion
  counts, so another tool of the window can lose the messages by it.
  A tip that shows gets TTN_SHOW again when its tool is moved to another
  window, and goes within half a second.
- Once the program has put W back past A and COMCTL32, COMCTL32 doesn't
  come into the chain again, not even for a new tooltip or up-down control.
- COMCTL32's procedure that the program puts back after COMCTL32 left the
  chain takes the messages, and W gets none. A new tool or buddy works, and
  the process goes on to its end. The first message there gives the window
  another procedure, which has not DefWindowProcA's address, and sets the
  window's text and answers 0 for WM_SETTEXT as that does.

## What rust-dos does

`results-rust-dos-main.txt` is from main at 08fe71741: with A over it,
COMCTL32 takes a second place in the chain, and A and COMCTL32 call each
other. `results-rust-dos-branch.txt` is from the change that this folder
came with. It differs from Windows 98 SE's log only once the program has put
COMCTL32's procedure back: the window's procedure is DefWindowProc then, and
WM_SETTEXT returns 1, as from every DefWindowProc of rust-dos's, where
Windows gives 0 and sets the text all the same (`fixtures/probe-ctl3d`).
The `id` of some lines is a window's handle.

## Running it

`build.cmd` builds TIPSUB.EXE in an x86 Visual Studio developer prompt. Run
it with `tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\TIPSUB.EXE`, read `C:\PRB\TIPSUB.TXT` and wait for `done`.
