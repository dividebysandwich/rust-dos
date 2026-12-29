# WM_QUIT and a modal dialog

What WM_QUIT does to DialogBox and MessageBox, for the modal loop in
`src/win32/user32/dialog.rs`, which Win16 programs use too.

`quit.c`, built as a Win16 and as a Win32 program, opens a dialog whose
default button has the ID 5, one without a button, and a message box whose
default is No (7). WM_QUIT comes never, before the call, from a timer that
calls PostQuitMessage while the dialog is open, or from one that posts it
to the dialog. A dialog that is still there after a second is ended with
9. Each line has the result, whether a WM_QUIT is there afterwards with
which code, and whether the owner is enabled.

`results-win98se.txt` is from Windows 98 SE in 86Box, the same from both
programs:

- WM_QUIT ends the dialog, whichever way it came.
- The result is the ID of the default button, or 1 without one.
- The program's own loop still gets the WM_QUIT, with its code.
- The owner stays disabled.
- A dialog that destroys itself and calls PostQuitMessage leaves the
  message too, and returns 0. The next dialog ends at it at once.

A task-modal message box without an owner isn't measured.

So Wine's test of dialogs (`tests/conformance/wine/user32/dialog.c`) makes
93 checks on Windows 98 SE: such a message ends its dialog with a disabled
button before the 3 checks of the timer.

The test `wm_quit_ends_a_dialog_box_and_stays_posted` in
`tests/win32/win32_tests.rs` covers the dialog without a button.

## Running it

Build with Open Watcom, with `INCLUDE` set to its `h` and `h/win` folders
for the first two commands, and `h` and `h/nt` for the others:

```sh
wcl -bt=windows -l=windows -zW quit.c
wrc -bt=windows quit.rc quit.exe
wcl386 -bt=nt -l=nt_win quit.c -fe=quit32.exe
wrc -bt=nt quit.rc quit32.exe
```

Then, for each of the two on Windows 98 SE:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "quit.exe=C:\QUIT.EXE" --run 'C:\QUIT.EXE' \
    --log 'C:\QUIT.TXT' --done done --timeout 160 --work WORK --out OUT
```
