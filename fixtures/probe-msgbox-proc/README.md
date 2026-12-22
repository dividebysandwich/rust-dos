# A message box's DWL_DLGPROC

NFL Football for Windows (#4014) loads CTL3D, which reads
`GetWindowLong(box, DWL_DLGPROC)` of a message box and calls the
procedure it finds there. These probes ask Windows 98 SE what that
procedure is and what it does when a program calls it directly.

`build.sh` builds the three programs with Open Watcom: `MBPROC.EXE` and
`MBCMD16.EXE` for Win16, `MBCMD32.EXE` for Win32.

## mbproc.c (Win16)

Opens a `MessageBox` and, from a timer callback while the dialog is
visible, reads `GetWindowLong(box, DWL_DLGPROC)`. When present, it calls
the returned procedure directly with `WM_CTLCOLOR` for the OK button,
checks that the dialog stays visible, and ends the dialog with
`EndDialog(box, 42)`.

`results-win98se-86box.txt`: `DWL_DLGPROC` is non-NULL (`proc=1`),
calling it with `WM_CTLCOLOR` returns 0 (`color=0`), the box stays
visible (`visible=1`), and `EndDialog(box, 42)` makes `MessageBox`
return `42`.

## mbcmd16.c (Win16) and mbcmd32.c (Win32)

Both open nine message boxes in turn, each with its own caption. A
timer callback finds the box, reads its `DWL_DLGPROC`, calls the
procedure with the case's messages and logs, after each call, the
return value and whether the box is still a window and visible. If the
box is still visible after the calls, it ends it with
`EndDialog(box, 42)` (`enddialog42`). `result` is what `MessageBox`
(Win16) or `MessageBoxA` (Win32) returned. The cases:

- `colors` (MB_OKCANCEL): Win16 `WM_CTLCOLOR` with `CTLCOLOR_BTN` (the
  OK button), `CTLCOLOR_DLG`, `CTLCOLOR_STATIC` and `CTLCOLOR_MSGBOX`;
  Win32 `WM_CTLCOLORBTN` (the OK button), `WM_CTLCOLORDLG` and
  `WM_CTLCOLORSTATIC`. wParam is a DC of the box.
- `okcancel-idok`, `-idcancel`, `-idno`, `-id1234` (MB_OKCANCEL):
  `WM_COMMAND` with that ID and lParam 0. The box has no IDNO or 1234
  button.
- `okcancel-idok-click` (MB_OKCANCEL): `WM_COMMAND` with IDOK,
  `BN_CLICKED` and the OK button's handle.
- `ok-idcancel` (MB_OK) and `yesno-idcancel` (MB_YESNO): `WM_COMMAND`
  IDCANCEL to a box with no Cancel button.
- `yesno-idyes` (MB_YESNO): `WM_COMMAND` IDYES.

The Win32 probe logs each return as a whole 32-bit value in hex, the
Win16 one as its 16 bits.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md) (ax6bc, Pentium II 350,
128 MB), from a copy of an installed disk image, with the program on
the `run=` line of `WIN.INI`:

```
rust-dos-lock shared --name guest-probe-mbcmd16 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put MBCMD16.EXE='C:\MBCMD\MBCMD16.EXE' \
    --run 'C:\MBCMD\MBCMD16.EXE' --log 'C:\MBCMD\MBCMD16.TXT' \
    --done done --out results-mbcmd16-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out results-mbcmd16-rust-dos-branch.txt
```

and the same with `MBCMD32`. `results-*-rust-dos-branch.txt` are the
built-in Windows 98 SE of this branch, `results-*-rust-dos-main.txt`
that of main (a0fb2a697), both run by the same script with
`--no-86box`.

## Results

On Windows 98 SE, Win16 and Win32 alike:

- `DWL_DLGPROC` of a message box is non-NULL.
- The `WM_CTLCOLOR` messages return FALSE and leave the box open.
- `WM_COMMAND` with an ID that ends the box returns TRUE, the box is
  hidden at once, and `MessageBox` returns that ID: IDOK, IDCANCEL,
  IDNO and IDYES. IDNO ends an MB_OKCANCEL box, which has no No button,
  with 7.
- IDCANCEL to an MB_OK box ends it with IDOK (1). IDCANCEL to an
  MB_YESNO box and ID 1234 to an MB_OKCANCEL box return FALSE and leave
  the box open.
- The control's handle and `BN_CLICKED` in the message change nothing.

In the Win32 log the low word is that BOOL and the high word isn't 0
for most calls: 0002 for FALSE, FFFD or FFED for TRUE, and 0000 once.
The values change between calls of the same kind (IDOK gave FFFD
without the button's handle and FFED with it), as a leftover register
would. On Windows 98 a message box is USER's 16-bit dialog, whose
procedure returns its BOOL in AX, so the 32-bit return seems to carry
whatever DX held. That is a reading of the values; the probe doesn't
show it.

The branch gives the same values as Windows 98 SE for every Win16 call,
and the same low word for every Win32 call, with 0 for the high word.
Main has no procedure at `DWL_DLGPROC` (`proc=0`), so the probes end
each box with `EndDialog(box, 42)`.
