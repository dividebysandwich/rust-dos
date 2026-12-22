# CFile's virtual table and what probe-mfc42-exceptions left open

`prb.c` runs inside `AfxWinMain`, in InitInstance, and logs:

- which slot of a CFile's virtual table holds which exported method
  ("5186@10" is CFile::Open in slot 10), and what the destructor in slot
  1 does with the flag 1;
- whether a child process that inherits handles can use an open CFile's
  handle, with the mode 40h and with 80h (modeNoInherit) added;
- FindOneOf (2784) after `_setmbcp(932)`, with characters of two bytes
  whose second one is a backslash;
- LoadString (4160) and Format (2817) with the ID of a string that only
  SHELL32.DLL has, before and after a CDynLinkLibrary for that DLL
  exists;
- the owner of AfxMessageBox's box (1200) while the program has no main
  window, and which windows are disabled during and after it, and the
  same with a main window that has an owner and a popup of its own, with
  a main CWnd that has no window, and with a main window that is a
  child;
- LoadString and Format with strings of two extension libraries of ours,
  `EXTA.DLL` and `EXTB.DLL`, whose blocks of 16 strings the program or
  the other library has too, with IDs that two of the modules have, and
  with IDs above FFFFh;
- the text, type and help context that ReportError (5651) gives a
  DoMessageBox of the program's own;
- CreatePointFont (2243), CGdiObject::Attach (1641) and CDC::Attach (1640)
  on an object that holds a handle, CFile::Open on an open file, and the
  modes 2000h, 2001h, 50h, 60h and 70h;
- OsErrorToException (5208) for the errors from 2000 to 20000;
- in a process each, since they don't return: the title of a box without
  a CWinApp, with one that has no name yet and with a name given to its
  constructor, `Mid` (4278) with a start and count whose sum passes
  7FFFFFFFh, and the exceptions that CFile's opening constructor (353)
  throws.

`results-win98se.txt` is from the system's MFC42 6.00.8447 and
`results-421.txt` from the 4.21.7022 that Combat Flight Simulator
installs, both on Windows 98 SE in 86Box. They differ in the version
line, in the modes 50h to 70h, which 4.21 refuses, and in a box without
a CWinApp, where 4.21 faults.

## What Windows does

- **The table:** GetRuntimeClass 0, the destructor 1, GetPosition 5,
  GetFileName 6, GetFileTitle 7, GetFilePath 8, SetFilePath 9, Open 10,
  Duplicate 11, Seek 12, SetLength 13, GetLength 14, Read 15, Write 16,
  LockRange 17, UnlockRange 18, Abort 19, Flush 20, Close 21 and
  GetBufferPtr 22.
- **The destructor** closes the file, frees the object with the flag 1,
  and returns it.
- **modeNoInherit** keeps the handle from the child process. Without it
  the child can use the handle.
- **FindOneOf** compares whole characters: the second byte of one is
  never found by itself, and a character of two bytes in the set is
  found.
- **Strings:** LoadString and Format find a string of a registered
  extension library that the program lacks, and still the program's own.
  Another string of the same block in the program or in a library
  searched earlier doesn't hide it. Of two modules with one ID, the
  program's string counts first, then that of the newest library. IDs
  above FFFFh have no string.
- **ReportError** passes DoMessageBox the exception's own message first,
  with its help context, also when a string ID is given and when the
  message is empty. An exception without one passes the string of the
  ID, whole at 700 characters, and an empty text for an absent one. ID 0
  gives a general text. The type is passed on as it is, and the answer
  is returned. The last error isn't in the log: that GetErrorMessage
  still sees the program's own is inferred from the message coming
  before the string.
- **The box's owner** without a main window is the thread's active
  window. A window that owns that one is disabled too while the box is
  up, and both are enabled after it. A window that isn't related stays
  enabled, and with no window the box has no owner.
- **With a main window** that has an owner, the main window owns the box
  even when its owner or its popup is the active one, and its owner is
  disabled too. A main window that is a child leaves the box to its
  parent. A main CWnd without a window leaves the box without an owner,
  and no window is disabled.
- **The box's title** is the application's name. Without a CWinApp it is
  the program's path. A CWinApp without a name, before AfxWinMain, gives
  the title that MessageBox has for none.
- **An object in use:** CreatePointFont and both Attach take the new handle.
  The old one stays, and after CreatePointFont and CDC::Attach it is still
  mapped to the object. CDC::Attach sets the attribute context too. Attach
  of 0 returns 0 and keeps the handle. Open on an open CFile replaces its
  handle without closing it.
- **More modes:** 50h to 70h share nothing, as 0 does, and 2000h without
  1000h changes nothing.
- **Errors** from 2000 to 20000 have the cause 1.
- **Exceptions:** the opening constructor throws a CFileException with
  the cause, error and full table for a file in use and a read-only one.
  `Mid` throws a CMemoryException when start and count add up to more
  than 7FFFFFFFh.

## What the built-in Windows does differently

- The runtime has no version resource, so there is no version line.
- CFile's table has the methods that the built-in MFC42 exports: slots 0,
  1, 10, 14, 16 and 21. The others are empty.
- The built-in SHELL32.DLL has no strings, so the first string cases say
  nothing there. The ones with our own libraries do.
- The built-in MFC42 lacks the destructor of CDynLinkLibrary (655).
- `Mid` returns the rest of the string where Windows throws (#4955).

## Running it

Build with `build.cmd` in an empty folder, from an x86 developer command
prompt of Visual Studio 2022. Then, for Windows 98 SE in 86Box:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "BUILD/prb.exe=C:\PRB.EXE" --put "BUILD/exta.dll=C:\EXTA.DLL" \
    --put "BUILD/extb.dll=C:\EXTB.DLL" --run 'C:\PRB.EXE' \
    --log 'C:\PRB.TXT' --done done --timeout 300 --work WORK \
    --out BUILD/results-win98se.txt
```

Add `--put "MFC42=C:\MFC42.DLL"` for the other runtime.

`check.plan.json` runs `prb.exe` on the built-in Windows, from a folder
with only that file and the two DLLs (`--arg installed=DIR`).
`overlay-C/PRB.TXT` of the run should equal `results-win98se.txt` but for
the differences above. The rebuilt files need their own hashes in
`files.json`.
