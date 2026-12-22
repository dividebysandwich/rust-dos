# MFC42 strings, exceptions, CFile::Open and message boxes

Combat Flight Simulator (WWII Europe Series, English retail CD) imports
these MFC42 functions by ordinal. `prb.c` calls each one on the runtime
that Windows 98 SE has, 6.00.8447.0 (`results-win98se.txt`), and on the
4.21.7022 that the game installs (`results-421.txt`). The built-in
MFC42 does what 6.00 does.

| Ordinal | Function |
|---|---|
| 350 | CException::CException() |
| 354 | CFile::CFile() |
| 1187 | AfxIsValidAddress |
| 1200 | AfxMessageBox |
| 2243 | CFont::CreatePointFont |
| 2512 | CWinApp::DoMessageBox |
| 2784 | CString::FindOneOf |
| 2817 | CString::Format with a string ID |
| 3123 | CArchiveException::GetErrorMessage |
| 3127 | CFileException::GetErrorMessage |
| 4278 | CString::Mid with a count |
| 5186 | CFile::Open |
| 5208 | CFileException::OsErrorToException |
| 5651 | CException::ReportError |
| 5710 | CString::Right |
| 5862 | CUIntArray::SetAtGrow |

The ordinals have no names in the runtime's export table. The names here
are for reading, and the probe's results are what the implementation
follows. 1789, 1832 and 1835 are the runtime classes of
CArchiveException, CException and CFileException.

## What the runtime does

- **Slices (5710, 4278):** a negative start or count is zero, and a
  count past the end stops there. An empty slice is the shared empty
  string. A slice that is the whole string shares its buffer in 6.00
  and copies it in 4.21. A NUL inside the text is kept.
- **FindOneOf (2784)** returns the index of the first of the characters,
  or -1. It stops at a NUL inside the text.
- **Format (2817)** with an ID that has no string gives an empty string.
- **SetAtGrow (5862)** grows the array as CObArray's does, and clears
  the gap.
- **AfxIsValidAddress (1187)** refuses NULL even for no bytes. No bytes
  are valid elsewhere, in memory that isn't committed too.
- **CException() (350)** takes no argument, sets the field at 4 to 1 and
  leaves the next one as it was. The class is 8 bytes. Its
  GetErrorMessage empties the buffer, writes 0 as the help context and
  returns FALSE.
- **GetErrorMessage (3127, 3123)** always returns TRUE, cuts the message
  to the room, and gives the help context F1A0h plus a file's cause or
  F1B0h plus an archive's. Causes without a message leave the buffer
  empty. The log doesn't quote MFC's messages: it says whether there was
  one and whether it held the file's name.
- **ReportError (5651)** shows the exception's message, else the string
  of the given ID, else a general message. It asks DoMessageBox, the
  virtual method in slot 37 of the program's CWinApp, and returns its
  answer. So does AfxMessageBox (1200).
- **DoMessageBox (2512)** titles the box with the application's name. A
  type without an icon gets the exclamation mark, except for Abort,
  Retry, Ignore and for Retry, Cancel. The last active popup of the main
  window owns the box. A main window that isn't the owner is disabled
  while the box is up.
- **CFile() (354)** has the handle -1, a zero flag and an empty name.
- **CFile::Open (5186)** returns FALSE when Windows refuses the file,
  and gives a CFileException the cause, Windows' error and the name as
  it was passed. The CFile keeps the full path either way. The access,
  sharing and creation of each mode are in the log. An access of 3 opens
  the file for neither reading nor writing in 6.00, and fails with error
  87 in 4.21. The constructor that opens a file (353) throws an exception
  with the same fields.
- **Causes:** the log has the cause that CFileException::
  OsErrorToException (5208) gives each Windows error below 2000. Open
  gives the same ones.
- **CreatePointFont (2243)** takes tenths of a point. The LOGFONT's
  height is negative, in the logical units of the CDC's attribute
  context, or in the screen's dots without a CDC. The character set is
  DEFAULT_CHARSET, and the face is cut to 31 characters.

Windows 98's GetHandleInformation fails, so the log can't show whether
mode 80h (modeNoInherit) keeps the handle from being inherited.
`fixtures/probe-mfc42-file-table` does, and also asks about CFile's
virtual table, FindOneOf in a double-byte code page, strings of an
extension library and a message box without a main window.

`fixtures/probe-mfc42-file-table` also covers `Mid` with a start and a
count whose sum passes 7FFFFFFFh, a main window that has an owner, and
what ReportError passes on.

## What the built-in Windows does differently

`check.plan.json`'s log has these differences from
`results-win98se.txt`, none of them MFC42's:

- the runtime has no version resource, so there is no version line;
- CreateFileA refuses the name `a*b?.bin` with error 123, where Windows
  98 SE gives 2 (#4945);
- a message box lists its buttons after its icon and text;
- a message box enables its owner again when the program had disabled it
  before the box, where Windows 98 SE leaves it disabled (#4945).

## Running it

Build with `build.cmd` in an empty folder, from an x86 developer command
prompt of Visual Studio 2022. Then, for Windows 98 SE in 86Box:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "BUILD/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' \
    --log 'C:\PRB.TXT' --done done --timeout 180 --work WORK \
    --out BUILD/results-win98se.txt
```

Add `--put "MFC42=C:\MFC42.DLL"` for the other runtime.

`check.plan.json` runs `prb.exe` on the built-in Windows, from a folder
with only that file (`--arg installed=DIR`). `overlay-C/PRB.TXT` of the
run should equal `results-win98se.txt`. A rebuilt `prb.exe` needs its
own hash in `files.json`.
