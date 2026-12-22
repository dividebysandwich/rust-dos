# BM_SETCHECK and a group of radio buttons on Windows 98 SE

LEGO Island's CONFIG.EXE has three pairs of automatic radio buttons in
one run without `WS_GROUP`, and sets each pair with `CheckRadioButton`.
`radio.c` makes six buttons in such a run, in a window and in a dialog
box, and writes each button's `BM_GETCHECK` after `CheckRadioButton`,
`CheckDlgButton`, `BM_SETCHECK` and `BM_CLICK`. A `+` marks a button
that has `WS_TABSTOP`. For some clicks it also writes the messages that
the buttons and the parent get.

`results-win98se-86box.txt` is its output on Windows 98 SE in 86Box 6.0
(line ends changed to LF). It was built with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -mwindows -Wall -o radio.exe radio.c
```

and run with `tools/guest_probe.py --kind windows`, with `--put` for the
program, `--run` and `--log 'C:\RADIO.TXT'`. The first line of the log is
`GetVersion`'s result. The clicks with messages were made in the plain
window without `WS_GROUP` and in the dialog box on the screen.

## Results

- `BM_SETCHECK` with 1 checks an automatic radio button and leaves the
  others of its group as they are, so several can be checked at once.
  `CheckDlgButton` and `CheckRadioButton` do the same: three calls of
  `CheckRadioButton` for three pairs leave three buttons checked.
- `BM_CLICK` on an automatic radio button goes once around the group,
  from the button itself on. Each window gets `WM_GETDLGCODE`, and each
  radio button then `BM_SETCHECK`, with 1 for the clicked one and 0 for
  the others. The parent gets `WM_COMMAND` after all of them. A button
  that was checked already does the same.
- That unchecks the plain radio buttons (`BS_RADIOBUTTON`) of the group
  too. Check boxes and push buttons in it get no `BM_SETCHECK`. A radio
  button that is disabled or hidden keeps its check.
- The group ends before the next `WS_GROUP`. When the only `WS_GROUP` is
  on the last button, the group goes from there on to the first ones, so
  a click on the third unchecks the last.
- `BM_CLICK` on a plain radio button (`BS_RADIOBUTTON`) changes no check.
- A radio button has `WS_TABSTOP` while it is checked, whichever way that
  came about.
- `WS_GROUP` on the first button of the run, a dialog box in place of a
  window, and a call from `WM_INITDIALOG` give the same checks for the
  first part of the calls.
- A clicked button that answers `WM_GETDLGCODE` without
  `DLGC_RADIOBUTTON` gets no `BM_SETCHECK`, while the others lose their
  check.
- A click on a disabled button goes round the group without an end, as
  the walk never comes back to it. The probe stops itself there after 40
  messages. rust-dos goes round once and sends `WM_COMMAND`.
