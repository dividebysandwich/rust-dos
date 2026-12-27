# A child dialog with no tab stops in a hidden window, on Windows 98 SE

This probe was for #3862, Spearhead's mission editor
(`SphMissionEd.exe`, an MFC program). Its frame window is made hidden,
and gets two dialog bars: modeless dialogs with WS_CHILD | DS_SETFONT,
whose controls have no WS_TABSTOP. Then its document's OnNewDocument
calls AfxGetMainWnd(), which during the frame's creation falls back to
GetActiveWindow(). The built-in Windows returned 0 there, and the
editor read a member of a null frame. The probe asks Windows 98 SE
whether making such a dialog activates the hidden window.

`dlgact.c` makes, four times, a hidden WS_OVERLAPPEDWINDOW window and a
dialog in it with CreateDialogIndirectParamA, from a template with a
button (id 100) and a static control with WS_GROUP (id 101):

- A: a WS_CHILD dialog, no control with WS_TABSTOP, WM_INITDIALOG
  returns TRUE (as MFC's AfxDlgProc does for a dialog bar);
- B: as A, with WS_TABSTOP on the button;
- C: as B, with WM_INITDIALOG returning FALSE;
- D: as B, with DS_CONTROL on the dialog.

For each it logs to `C:\DLGACT\DLGACT.TXT` the active window, the focus
and the foreground window after the hidden window, after
CreateDialogIndirectParamA and after the queue is empty, WM_INITDIALOG's
wParam, and GetNextDlgTabItem(dialog, NULL, FALSE) and
(dialog, NULL, TRUE). Windows are named by what they are to the probe
("main", "dialog", "control N"); "other" is any other window, such as
the shell's, or a control while the dialog's handle isn't known yet,
during WM_INITDIALOG.

`build.cmd` builds `DLGACT.EXE` with Visual Studio 2022's compiler
(14.44) for x86, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with the program started from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, with CRLF turned into
LF:

```
rust-dos-lock shared --name guest-probe-dlgact -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dialog-bar-focus/dlgact.exe='C:\DLGACT\DLGACT.EXE' \
    --run 'C:\DLGACT\DLGACT.EXE' --log 'C:\DLGACT\DLGACT.TXT' --done done \
    --rust-dos path/to/rust-dos.exe
```

## Results

- **With no tab stop, GetNextDlgTabItem gives the first control.** In
  A, GetNextDlgTabItem(dialog, NULL, FALSE) was the button, which has
  no WS_TABSTOP, and WM_INITDIALOG's wParam wasn't 0. The log names it
  "other", since the probe doesn't know the dialog's handle yet then,
  so it doesn't show which control it was. With TRUE GetNextDlgTabItem
  gave 0 in all four, as with a tab stop.
- **That control gets the focus, which activates the hidden window.**
  After CreateDialogIndirectParamA in A and B, the hidden main window
  was the active and the foreground window, and the button had the
  focus. The main window was still hidden.
- **Only a WM_INITDIALOG that returns TRUE does it.** In C nothing was
  active and nothing had the focus.
- **A DS_CONTROL dialog gets 0 as WM_INITDIALOG's wParam,** and in D
  nothing was activated either.

The built-in Windows of main (f4a989491) returned 0 from
GetNextDlgTabItem in A, gave A's WM_INITDIALOG 0, activated nothing in
A, and gave D's WM_INITDIALOG the button.
