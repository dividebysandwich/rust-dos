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
`GetVersion`'s result.

`radio16.c` is a smaller 16-bit program with four buttons in one run, and
`results16-win98se-86box.txt` its log (`C:\RADIO16.TXT`) from the same
system. It was built with Open Watcom:

```sh
wcl -zq -bt=windows -l=windows -ms -zW -fe=radio16.exe radio16.c
```

## Results

- `BM_SETCHECK` with 1 checks an automatic radio button and leaves the
  others of its group as they are, so several can be checked at once.
  `CheckDlgButton` and `CheckRadioButton` do the same: three calls of
  `CheckRadioButton` for three pairs leave three buttons checked.
- `BM_CLICK` on an automatic radio button goes once around the group,
  from the button itself on. Each window gets `WM_GETDLGCODE`. One whose
  answer has `DLGC_RADIOBUTTON` then gets `BM_SETCHECK`, with 1 for the
  clicked button and 0 for the others. The parent gets `WM_COMMAND` after
  all of them. A button that was checked already does the same, and so
  does the space bar.
- That unchecks the plain radio buttons (`BS_RADIOBUTTON`) of the group
  too. Check boxes and push buttons in it get no `BM_SETCHECK`, unless
  they answer with `DLGC_RADIOBUTTON`. The others that are disabled or
  hidden aren't asked and keep their check.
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
- A click on a disabled or hidden button goes round the others without
  an end, as the walk never comes back to it. The probe enables and shows
  the button after 40 messages, and the click then ends there. rust-dos
  goes round once and sends `WM_COMMAND`.
- In the 16-bit program, `CheckRadioButton`, `BM_SETCHECK` and a click
  with the mouse's messages do the same.

rust-dos writes the same two logs, apart from the endless rounds.
