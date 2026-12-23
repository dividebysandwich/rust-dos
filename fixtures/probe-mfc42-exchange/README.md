# DDX_Text, the DDV checks and CRichEditCtrl in MFC42

Combat Flight Simulator (WWII Europe Series) reads its dialogs' numbers
and names with DDX_Text, checks them with DDV_MaxChars and DDV_MinMaxInt,
and shows its texts in rich edit controls. The built-in MFC42 had none of
these functions.

`prb.c` runs inside `AfxWinMain`, in InitInstance, with functions called
by ordinal. It calls CWnd::UpdateData for a window with two edit controls,
whose DoDataExchange is the probe's, and its CWinApp has a DoMessageBox of
its own. It logs:

- DDX_Text of an int (2362) and of a CString (2370), saving and loading;
- DDV_MaxChars (2289) and DDV_MinMaxInt (2294);
- CDataExchange::Fail (2737), and what DDX_Control (2302) leaves in the
  CDataExchange;
- controls that aren't there, also when CDialog::OnInitDialog (4710)
  loads a modal dialog or one from CDialog::Create (2086);
- the limits that EM_LIMITTEXT, CB_LIMITTEXT and EM_EXLIMITTEXT leave in
  edit controls, a combo box and rich edit controls of both versions;
- CRichEditCtrl's Create (2111), SetSel (6134), SetSelectionCharFormat
  (6136), SetParaFormat (6070) and destructor (781), with the messages
  that reach the control.

A box's text is logged only when it is the program's own: `prb.rc` has
strings with every ID from F100h to F1FFh, where MFC's are, which the
last cases find.

`results-win98se.txt` is from the system's MFC42 6.00.8447 and
`results-421.txt` from the 4.21.7022 that the game installs, both on
Windows 98 SE in 86Box. They differ in the version line only.

## What Windows does

- **DDX_Text of an int** reads the first 31 characters of the control.
  Spaces and tabs may surround the number, and line ends may come before
  it. A zero is taken only when a "0" is the first character after spaces
  and tabs, so "-0", "+0" and a zero after a line end are refused. So are
  an empty text and anything after the number. A number that is too large
  becomes the largest or the smallest int. A refused text leaves the
  variable alone.
- **Loading** sets the control's text only when it differs, in case too,
  so an equal text leaves the selection and sends no EN_CHANGE.
- Both keep the control in the CDataExchange (offset 8) and mark it as an
  edit control (offset 12). DDX_Control keeps the control that it
  attaches, with 0 at offset 12.
- **DDV_MaxChars** refuses a longer string when saving. Otherwise, and
  when loading, it limits the last control's text (EM_LIMITTEXT).
  **DDV_MinMaxInt** does nothing when loading.
- **EM_LIMITTEXT** takes the low 16 bits in an edit control. 0 gives a
  limit of 65535, or 32766 if it has one line, which is the most that one
  line takes. CB_LIMITTEXT does the same to a combo box's edit control.
  Rich edit controls take the whole number, and 65536 for 0.
- **A refused value** shows a box through CWinApp::DoMessageBox, with the
  string's ID as the help context: F110h and type 0 for a text that is no
  number, F112h for the range and F114h for the length, both of type 30h.
  The strings are looked for in the program first, and %1 and %2 are the
  numbers. Then the control gets the focus, with all of an edit control's
  text selected, and UpdateData returns 0. What follows in DoDataExchange
  doesn't run.
- **CDataExchange::Fail** does the same without a box. When loading, or
  without a last control, it leaves the focus alone.
- **A control that isn't there** gives a box of type 30h with the help
  context 0, also when loading. The focus stays, and UpdateData returns 0.
  When that happens in CDialog::OnInitDialog, it returns 0 and a modal
  dialog closes with -1. CDialog::Create destroys the window and returns 0,
  as it does when OnInitDialog calls EndDialog.
- **CDialog::Create** sets the flag 10h (offset 40) and the result -1
  (offset 48), as DoModal does. The first OnOK or EndDialog clears the
  flag, sets the result and posts one more WM_NULL. Later ones leave the
  result.
- **CRichEditCtrl::Create** loads RICHED32.DLL and makes a RICHEDIT window
  with the style as it is given. It works without a parent.
- **SetSel** sends EM_EXSETSEL, which answers with the selection's end, or
  with 0 in RICHED20's control.
  SetSelectionCharFormat and SetParaFormat write the structure's size, 60
  and 156, into the program's structure and send EM_SETCHARFORMAT (for the
  selection) and EM_SETPARAFORMAT.
- **The destructor** destroys the window and leaves CObject's table, also
  without a window.

## What the built-in Windows does differently

- The runtime has no version resource, so there is no version line.
- The built-in rich edit control answers its format messages with 1, and
  its text has no paragraph mark at the end, so a selection that reaches
  the end ends two characters earlier.
- An exception can't pass a DoDataExchange that has an exception handler
  of its own. There, DDX_Control says nothing of a control that isn't
  there, and a refused value ends the program.

## Running it

Build with `build.cmd` in an empty folder, from an x86 developer command
prompt of Visual Studio 2022. Then, for Windows 98 SE in 86Box:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "BUILD/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' \
    --log 'C:\PRB.TXT' --done done --timeout 300 --work WORK \
    --out BUILD/results-win98se.txt
```

Add `--put "MFC42=C:\MFC42.DLL"` for the other runtime.

`check.plan.json` runs `prb.exe` on the built-in Windows, from a folder
with only that file (`--arg installed=DIR`). `overlay-C/PRB.TXT` of the
run should equal `results-win98se.txt`, but for the differences above. A
rebuilt `prb.exe` needs its own hash in `files.json`.
