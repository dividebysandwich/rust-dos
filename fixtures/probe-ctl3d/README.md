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
  buttons and combo boxes. The second changes the dialog's too, and its face
  gets the button color. `Ctl3dSubclassCtl` gives 0 for a button and a combo
  box.
- An edit control and a list box get a sunken frame, with a border or
  without: the outer lines a pixel outside the control, the inner ones on
  its first pixel. The frame goes along when the control moves, and goes
  when it hides or is destroyed. A black frame or rectangle and a
  black-filled one are sunken frames, a white frame a raised one, and a gray
  rectangle an etched one. What is inside them isn't painted.
- `Ctl3dCtlColorEx` gives a brush in the button color for a dialog, a static
  control and a button, and 0 for an edit control and a list box.
- After `Ctl3dAutoSubclass`, a dialog of a program for 3.10 without
  DS_3DLOOK gets all of that by itself, for controls made in WM_INITDIALOG
  too. One with DS_3DLOOK, and a program for 4.0, get nothing.
- A dialog's own frame doesn't change, unless the dialog passes its
  WM_NCPAINT, WM_NCACTIVATE and WM_SETTEXT to `Ctl3dDlgFramePaint` and has
  DS_MODALFRAME. That returns what DefWindowProc does, 1 for WM_NCACTIVATE
  and 0 for the others, and draws a line in the shadow's color at the
  frame's top and left, and a sunken frame around the caption, active or
  not. In a program for 3.10 its top line is above the caption. In one for
  4.0 the frame is a pixel smaller, inside the caption, with a line in the
  button color on each side of it.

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

`flags.c` (`results-flags-win98se-86box.txt`, built with `more.c` beside it,
and `flag310.exe` as its copy for 3.10) looks at the flags and the rest:

- `Ctl3dSubclassDlg` and `Ctl3dSubclassDlgEx` give 1 for any flags. 02h is
  for list boxes, 04h for edit controls, 10h for static texts and 20h for
  static frames and rectangles. No other bit of the low 16, nor 10000h,
  changes a control's procedure, and `Ctl3dSubclassDlgEx` changes the
  dialog's with all of them, 10000h and 0 too.
- `Ctl3dDlgFramePaint` draws the frame of a window with a caption and
  DS_MODALFRAME, whether it is a dialog or has a class of its own. It leaves
  the corners of the others as DefWindowProc draws them: without
  DS_MODALFRAME, with any border, and with DS_MODALFRAME alone. It gives 0
  for WM_SETTEXT for all of them.
- A list box and an edit control without a border get the frame too, and
  keep it when they are painted again. In a program for 3.10 a list box
  is a pixel larger on each side than it was asked to be.
- A brush that the dialog procedure returns for a WM_CTLCOLOR message is
  the one that is used.
- A message box has DS_3DLOOK and looks the same with and without
  `Ctl3dAutoSubclass`.
- While nothing is registered, every function gives 0 but
  `Ctl3dUnAutoSubclass`, which gives 1, and `Ctl3dDlgFramePaint`, which
  gives 1 for WM_NCACTIVATE and 0 for WM_SETTEXT, as before.

The built-in one has the functions that the two programs call. It lacks
the window procedures that the DLL exports (`BtnWndProc3d` and the like),
`Ctl3dDlgProc` and `Ctl3dSetStyle`. A control of another class than its
type for `Ctl3dSubclassCtlEx` keeps its look.

The same programs were run on the built-in Windows (their logs aren't
here). The DLL gave Windows 98 SE's answers and corners, but for these
differences, which come from USER32:

- A dialog of a program for 3.10 looks as one for 4.0 does: a gray face,
  and controls with WS_EX_CLIENTEDGE where Windows 98 SE keeps the white
  face and WS_BORDER. Its windows have 4.0's frames, and its list boxes
  aren't larger.
- DefWindowProc gives 1 for WM_SETTEXT, where Windows 98 SE gives 0.
- An empty list box has the background color of its DC, where Windows 98 SE
  paints it with the brush of WM_CTLCOLORLISTBOX.
- An edit control asks for its color less often while it is made and shown.

No probe called `Ctl3dSubclassCtl` for an icon, or gave the flags a static
control of another type than a text, an icon, a frame or a rectangle. The
built-in one leaves an icon alone in both, and treats the others as texts.
