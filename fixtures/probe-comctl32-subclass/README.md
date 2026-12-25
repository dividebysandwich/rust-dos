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
  the mouse moved onto the tool, or -1 for one that is gone, and in three
  cases the flags that TTM_GETTOOLINFO gives;
- for up-down controls, their positions after the buddy got the up key;
- for a label, whether A gets WM_DESTROY (D) and WM_NCDESTROY (N).

A stops passing messages on when it is nested 20 times. The cases in which
the program puts COMCTL32's procedure back itself run in processes of their
own, as they may not come back.

## What Windows 98 SE does

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the standard
machine of `docs/guest-probes.md`.

- COMCTL32 takes a place in the window's chain once. With A over it, more
  tools, another tooltip or the same buddy again change nothing in the
  chain.
- It leaves the chain when the last tool, tooltip or buddy goes and its
  procedure is the window's. With A over it, it stays below A and passes
  the messages on. Adding a tool twice takes two deletions.
- Every tooltip with a tool of the window gets the mouse's messages.
- With two up-down controls the last one gets the keys. When it goes, the
  first doesn't get them back, and COMCTL32's procedure stays.
- A over the edit control of a label gets WM_DESTROY and WM_NCDESTROY.
- TTM_GETCURRENTTOOL gives the tool that the mouse is on at once, before
  its tip shows.
- TTM_SETTOOLINFO changes the flags that TTM_GETTOOLINFO gives, and nothing
  in the chain. A tool that loses TTF_SUBCLASS goes on getting the mouse's
  messages, also of a window whose tool was then deleted, which COMCTL32
  doesn't leave. One that gets TTF_SUBCLASS gets none.
- Once the program has put W back past A and COMCTL32, COMCTL32 doesn't
  come into the chain again, not even for a new tooltip or up-down control.
- COMCTL32's procedure that the program puts back after COMCTL32 left the
  chain takes the messages, and W gets none. A new tool or buddy works, and
  the process goes on to its end.

## What rust-dos does

`results-rust-dos-main.txt` is from main at 08fe71741: with A over it,
COMCTL32 takes a second place in the chain, and A and COMCTL32 call each
other. `results-rust-dos-branch.txt` is from the change that this folder
came with. It differs from Windows 98 SE's log only in the flags that
TTM_GETTOOLINFO gives: Windows adds a 200h of its own.

## Running it

`build.cmd` builds TIPSUB.EXE in an x86 Visual Studio developer prompt. Run
it with `tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\TIPSUB.EXE`, read `C:\PRB\TIPSUB.TXT` and wait for `done`.
