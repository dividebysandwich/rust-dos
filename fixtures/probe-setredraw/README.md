# WM_SETREDRAW and the controls on Windows 98 SE

This probe was for #3049, Star Wars: Yoda Stories, whose speech bubbles
are multiline EDIT controls. To put a new text in one, the game hides
it, sends WM_SETREDRAW FALSE, sets the text, moves it, sends
WM_SETREDRAW TRUE and shows it again. The probe asks Windows 98 SE what
WM_SETREDRAW does to a control's WS_VISIBLE style, whether the control
is invalid after it, and what the ShowWindow after it does.

`redrprb.c` makes a window of its own class and, one at a time in it, a
multiline EDIT, a one-line EDIT, a STATIC, a BUTTON, a LISTBOX, a
child of its own class and, once it has loaded RICHED32.DLL, a
multiline RICHEDIT. For each it logs to `C:\YODAPRB\REDRPRB.TXT`
whether WS_VISIBLE is set after WM_SETREDRAW FALSE and TRUE on the
visible control, and then, in the game's order, after hiding it, what
ShowWindow returned, and whether GetUpdateRect finds anything to paint
("invalid"). Before each case it dispatches the messages waiting, so
that what is invalid afterwards is new.

`build.cmd` builds `REDRPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image. The program ran from the `run=` line of `WIN.INI`. Its log
is `results-win98se-86box.txt`, with CRLF turned into LF.

The same program ran on the built-in Windows 98 SE (`builtin_windows=true`,
`windows_version=98se`) of rust-dos at 491d6f877, a commit of #3040 that
doesn't change the controls, from `C:\YODAPRB`.

## Results

- **WM_SETREDRAW FALSE** clears WS_VISIBLE, and **TRUE** sets it, for
  every control but the LISTBOX, which keeps the style as it is and
  handles the message itself. So after the game's sequence the control
  is visible again before ShowWindow, which returns nonzero and changes
  nothing.
- **A multiline EDIT** is invalid after WM_SETREDRAW TRUE, both when it
  was visible and in the game's order, so it paints its new text. A
  one-line EDIT, a STATIC, a BUTTON, the program's own window and
  RICHED32's multiline RICHEDIT aren't invalidated.
- **A LISTBOX** hidden with ShowWindow stays hidden through
  WM_SETREDRAW, and ShowWindow returns 0 and leaves it invalid.

The built-in Windows matched all of it but the multiline EDIT, which
wasn't invalidated in either case, so Yoda Stories' bubbles stayed
empty. ShowWindow's nonzero value is 16 on Windows 98 SE and 1 on the
built-in Windows; programs test it only for zero.
