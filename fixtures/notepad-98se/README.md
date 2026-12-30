# Windows 98 SE's Notepad on the built-in Windows

## Release and setup

`NOTEPAD.EXE` from an installed Windows 98 SE, run on the built-in
Windows 98 SE. Its version isn't checked beyond the hash in
`files.json`. `--arg game=` is a folder with `NOTEPAD.EXE` in it, used as
C: with an overlay.

`toadforce.conf`: the built-in Windows 98 SE, a ToadForce,
`pentium_ii`, 64 MB. The `toadforce` setup draws in software, the
same on every host, and checks that at every stop. 100000 cycles,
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

## Scene: close-dialogs

    python fixtures/run.py fixtures/notepad-98se/close-dialogs.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

- **What it runs:** `NOTEPAD.EXE` from power-on, empty and untitled. At
  6 s it types `abc`; at 7 s File, Open asks whether to save the changes,
  and `n` at 9 s goes on to the Open dialog, which Alt+F4 closes at 11 s.
  At 13 s Alt+F4 asks about the changes again, and Alt+F4 at 15 s closes
  that box. At 17 s `x` is typed into the text again. Stops at 6, 7, 9,
  11, 13, 15, 17 and 18 s.
- **What it reaches:** WM_CLOSE in a file dialog and in a message box,
  which DefDlgProc turns into IDCANCEL while Cancel is enabled, and the
  owner enabled, with its edit control focused, after each (#5036).
- **Limits:** no dialog has its Cancel button disabled
  (`fixtures/probe-propsheet-close` has that).
- **Results:** on Windows with `68d1ca8bc`, two runs the same:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 6000 | 6000000010 | 16614 | `bbbf4a53bd270fb13c0bed4163f2b5df` | `66cd87f23941ef76be926a195b7c1058` |
| 7000 | 7000000010 | 20143 | `a469ae3bd80c70965dacd1361e13e3fe` | `66cd87f23941ef76be926a195b7c1058` |
| 9000 | 9000000010 | 27341 | `0d2f16c41b28032845b99b48f6727236` | `66cd87f23941ef76be926a195b7c1058` |
| 11000 | 11000000010 | 35704 | `823aecff9cb745d7664d3fbcacd1c53f` | `66cd87f23941ef76be926a195b7c1058` |
| 13000 | 13000000010 | 41565 | `d7d28d0858425b94d132717ce8a83ed7` | `66cd87f23941ef76be926a195b7c1058` |
| 15000 | 15000000010 | 48145 | `349269ca517082e355f360db72056199` | `66cd87f23941ef76be926a195b7c1058` |
| 17000 | 17000000010 | 53582 | `d7d28d0858425b94d132717ce8a83ed7` | `66cd87f23941ef76be926a195b7c1058` |
| 18000 | 18000000010 | 56297 | `852e239ccb1e52ff08d4dd0f9898d02d` | `66cd87f23941ef76be926a195b7c1058` |

## Scene: clipboard

    python fixtures/run.py fixtures/notepad-98se/clipboard.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=FOLDER

The S3 setup runs at 800×600 in 16-bit color, with a Pentium and 32 MB.
The plan starts Notepad at the DOS prompt, types and selects one line,
then uses Edit, Copy and Edit, Paste to duplicate it. The guest log
posts WM_COPY and WM_PASTE to its edit control. This reaches the shared
clipboard APIs also used by the Win16 OLE clipboard.
