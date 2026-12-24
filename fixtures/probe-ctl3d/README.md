# CTL3D32.DLL on Windows 98 SE

`ctl3d.c` loads the CTL3D32.DLL that Windows 98 SE has in its system
folder, version 2.31, and calls its functions around a dialog with ten or
so controls. It logs what they return, which windows got another
procedure, the colors in each control, and the pixels around the corners
of the controls (`k` black, `g` the shadow color, `.` the button color,
`w` white, `?` outside the screen or the DC). It writes
`C:\PRB\CTL3D.TXT`. The Wise installer of 1998 loads the DLL and paints
its pages in the button color only when it finds Ctl3dRegister.

It is built with MinGW-w64 (`i686-w64-mingw32-gcc-win32 -O1 -mwindows -o
ctl3dprb.exe ctl3d.c -lgdi32`). The program starts `ctl3d310.exe` at its
end, a copy whose subsystem version in the PE header is 3.10 in place of
4.0, for dialogs without Windows 95's look. `tools/guest_probe.py` ran
both on an English Windows 98 SE in 86Box 6.0, and
`results-win98se-86box.txt` is their log:

- `Ctl3dRegister` gave 0 after one `Ctl3dUnregister` too many, and 1 when
  called again. `Ctl3dUnregister` always gives 1. `Ctl3dEnabled` and
  `Ctl3dColorChange` give 1 while registered.
- `Ctl3dSubclassDlg` and `Ctl3dSubclassDlgEx` change the procedures of the
  static, edit and list box controls that the flags name, and not those of
  buttons and combo boxes. The second changes the dialog's too, and its
  face gets the button color. `Ctl3dSubclassCtl` gives 0 for a button and a
  combo box.
- An edit control and a list box get a sunken frame, with a border or
  without: the outer lines a pixel outside the control, the inner ones on
  its first pixel. The frame goes along when the control moves, and goes
  when it hides or is destroyed. A black frame or rectangle and a black-filled one are sunken
  frames, a white frame a raised one, and a gray rectangle an etched one. What is
  inside them isn't painted.
- `Ctl3dCtlColorEx` gives a brush in the button color for a dialog, a
  static control and a button, and 0 for an edit control and a list box.
- After `Ctl3dAutoSubclass`, a dialog of a program for 3.10 without
  DS_3DLOOK gets all of that by itself, for controls made in
  WM_INITDIALOG too. One with DS_3DLOOK, and a program for 4.0, get
  nothing.
- A dialog's own frame doesn't change, unless the dialog passes its
  WM_NCPAINT, WM_NCACTIVATE and WM_SETTEXT to `Ctl3dDlgFramePaint`. That
  returns what DefWindowProc does, 0 or 1, and draws a line in the shadow's
  color at the frame's top and left, and a sunken frame around the
  caption, active or not. In a program for 3.10 its top line is above the
  caption. In one for 4.0 the frame is a pixel smaller, inside the caption,
  with a line in the button color on each side of it.

`more.c` (`results-more-win98se-86box.txt`, built in the same way, with
`more310.exe` as its copy for 3.10) calls the others and tries more cases:

- After `Ctl3dSubclassDlgEx` the dialog procedure gets WM_CTLCOLOREDIT and
  WM_CTLCOLORLISTBOX twice: from the DLL, and from the procedure that the
  dialog had. WM_CTLCOLORDLG and WM_CTLCOLORSTATIC don't reach the
  procedure that the dialog had, also if that is the program's own.
- `Ctl3dSubclassCtlEx` takes the control and a type: 1, 2 and 4 (list box,
  edit control, static control) change its procedure whatever its class
  is, and 0, 3 and 5 don't. It returns 1 for each. The type 6 crashed the
  probe. `Ctl3dUnsubclassCtl` gives the procedure back.
- `Ctl3dAutoSubclassEx` takes the instance and flags. `Ctl3dUnAutoSubclass`
  ends it. All of these return 1, also a second time.
- `Ctl3dCtlColor` returns 0 for every control and leaves the DC alone.
  `Ctl3dWinIniChange` returns nothing useful.
- FreeLibrary forgets what was registered.

The built-in one has the functions that the two programs call. It lacks
the window procedures that the DLL exports (`BtnWndProc3d` and the like),
`Ctl3dDlgProc` and `Ctl3dSetStyle`. A control of another class than its
type for `Ctl3dSubclassCtlEx` keeps its look.
