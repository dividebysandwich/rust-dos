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
  window, and which windows are disabled during and after it.

`results-win98se.txt` is from the system's MFC42 6.00.8447 and
`results-421.txt` from the 4.21.7022 that Combat Flight Simulator
installs, both on Windows 98 SE in 86Box. Only the version line differs.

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
- **The box's owner** without a main window is the thread's active
  window. A window that owns that one is disabled too while the box is
  up, and both are enabled after it. A window that isn't related stays
  enabled, and with no window the box has no owner.

## What the built-in Windows does differently

- The runtime has no version resource, so there is no version line.
- CFile's table has the methods that the built-in MFC42 exports: slots 0,
  1, 10, 14, 16 and 21. The others are empty.
- The built-in SHELL32.DLL has no strings, and the built-in MFC42 lacks
  the destructor of CDynLinkLibrary (655), so the log's string cases say
  nothing there. The test
  `mfc42_dynamic_libraries_prepend_and_keep_separate_resource_handles`
  covers them.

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
