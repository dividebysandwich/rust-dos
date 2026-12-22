# Windows 98 SE's Notepad on the built-in Windows

## Release and setup

`NOTEPAD.EXE` from an installed Windows 98 SE, run on the built-in
Windows 98 SE. Its version isn't checked beyond the hash in
`files.json`. `--arg game=` is a folder with `NOTEPAD.EXE` in it, used as
C: with an overlay.

`toadforce.conf`: the built-in Windows 98 SE, a ToadForce,
`pentium_ii`, 64 MB. The `toadforce` setup draws in software, as a
deterministic run needs, and checks that at every stop. 100000 cycles,
from 1999-01-01 12:00:00.

## Scene: minimize

    python fixtures/run.py fixtures/notepad-98se/minimize.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

- **What it runs:** `NOTEPAD.EXE` from power-on, empty and untitled. At
  6 s a click on its minimize button minimizes it; at 8 s a double
  click on its minimized caption, at the bottom left, restores it.
  Stops at 6, 8 and 10 s.
- **What it reaches:** ShowWindow minimizing a top-level window and
  restoring it, and with it `USER32.ShowOwnedPopups` (#3220), which
  finds no owned window: Notepad has none open.
- **Limits:** no file is opened, and no dialog is open as it minimizes.

## Scene: save-prompt

    python fixtures/run.py fixtures/notepad-98se/save-prompt.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

- **What it runs:** `NOTEPAD.EXE` from power-on, empty and untitled. At
  6 s it types `abc`; at 7 s Alt+F4 brings the box that asks whether to
  save the changes; Escape at 9 s cancels it, and `x` at 10 s is typed
  into the text again. Stops at 6, 7, 9, 10 and 11 s.
- **What it reaches:** MessageBoxA with Notepad's window as the owner,
  which EnableWindow disables while its edit control has the focus,
  and enables again (#3715). The edit control has the focus again
  after the box: the `x` lands in the text.
- **Limits:** the box's owner isn't a dialog, so DefDlgProc's saving of
  the focus isn't reached.

## Scene: quit

    python fixtures/run.py fixtures/notepad-98se/quit.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

- **What it runs:** `NOTEPAD.EXE` from power-on, empty and untitled. At
  6 s File, Open brings the Open dialog, which Escape closes at 8 s; at
  9 s it types `abc`; at 10 s Alt+F4 brings the box that asks whether to
  save the changes, and `n` at 12 s ends Notepad without saving. Stops
  at 6, 8, 9, 10, 12 and 14 s.
- **What it reaches:** the modal loop of a dialog and of a message box,
  and the program's end after both. `emulator.log` says `NOTEPAD.EXE
  ended with exit code 0`.
- **Limits:** no WM_QUIT comes while a box is open
  (`fixtures/probe-win16-modal-quit` has that).

## Scene: open-typed

    python fixtures/run.py fixtures/notepad-98se/open-typed.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

- **What it runs:** `NOTEPAD.EXE` from power-on, empty and untitled. At
  6 s it types `abc`; at 7 s File, Save As opens the Save As dialog in
  My Documents, and at 9 s `note` is typed and Enter saves `note.txt`.
  At 11 s File, New empties the window, at 12 s File, Open shows
  `note.txt` in the Open dialog, and at 14 s `note` is typed and Enter
  opens it: at 16 s the window shows `abc` under the title `note.txt`.
  Stops at 6, 7, 9, 11, 12, 14 and 16 s.
- **What it reaches:** COMDLG32's Explorer-style `GetSaveFileNameA` and
  `GetOpenFileNameA` once each, with names typed without their
  extension, which the dialogs complete with the file type's `txt`,
  and the file written to the overlay and read back. A build before
  #3951's fix saves the file, but its Open dialog says "File not found"
  for `note` at 16 s.
- **Limits:** the folder is the one the dialogs start in; no other
  folder is opened.
