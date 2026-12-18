# Windows 98 SE's SETUPAPI.DLL

This probe is for DirectX Media 6.0's runtime patch on F1 World Grand
Prix's CD (`\dxmedia\DXM6PTCH.EXE`, #2830). It is an IExpress package
whose INF files say `RequiredEngine=Setupapi`, and the ADVPACK.DLL it
brings then installs them through SETUPAPI.DLL. On rust-dos main the
built-in Windows 98 SE had no SETUPAPI.DLL, so that ADVPACK gave up and
the package ended with 0x80070002 without installing anything. The
probe asks Windows 98 SE what the functions that ADVPACK looks up do,
and two that go with them (SetupGetFieldCount and
SetupFindNextMatchLineA).

`setupapi.c` writes two INF files of its own (`TEST.INF`, `MORE.INF`)
and source files to `C:\SAPROBE`, and logs to
`C:\SAPROBE\SAPROBE.TXT`:

1. SetupOpenInfFileA of a file that isn't there, of `TEST.INF` without
   its folder, and of its full path: the handle, the error and what the
   error line holds after the call (77 before it);
2. each line of a section (keys, a line without one, quoted fields and
   keys, spaces, `%name%` strings, `%11%`, `%49000%` before it is set,
   `%%`, an unknown `%name%` and `%1%`): SetupGetFieldCount, each
   SetupGetStringFieldA with the size it gives until one fails, and
   SetupGetLineTextA; SetupFindNextLine past the last line;
3. SetupFindFirstLineA of an empty section, a section that isn't there,
   keys in another case, with spaces, in quotes, and one that isn't
   there, each followed by SetupFindNextMatchLineA;
   SetupGetLineByIndexA in and past a section and in one that isn't
   there; SetupGetLineTextA by section and key, into a buffer too small,
   with no buffer, and for a key that isn't there;
   SetupGetStringFieldA into a buffer too small and with no buffer;
4. SetupSetDirectoryIdA of 49000 and of 5, and the line that uses
   `%49000%` after it;
5. SetupOpenAppendInfFileA with no name, with a file that isn't there
   and with `MORE.INF`, and the sections that both files have after
   it;
6. a queue: SetupInitDefaultQueueCallbackEx with no owner and
   INVALID_HANDLE_VALUE as the progress window, two SetupQueueCopyA (one
   source missing), and SetupCommitFileQueueA with a callback that logs
   each notification and passes it on to SetupDefaultQueueCallbackA,
   apart from a disk whose file isn't there and a failed copy, which
   would ask the user: it skips a failed copy and the disk named "Skip",
   and tells SETUPAPI to go on once for another disk, so the copy's
   error gives the path it tried; which files are there after it; the
   commit of an empty queue;
7. SetupInstallFromInfSectionA of a section of ADVPACK's keys with each
   flag from 1 to 800h, then of an install section with CopyFiles,
   AddReg, DelReg and UpdateInis: the registry part, the INI part and
   the file part apart, then all five flags (1Fh), the section of
   ADVPACK's keys with them, and a section that isn't there with them
   and with the registry flag alone;
8. a queue with two copies from one disk whose first source isn't
   there, which the callback skips when the disk is asked for, and two
   from another disk whose second source is there only compressed
   (`ZIP.TX_`, in the SZDD format of COMPRESS.EXE); an install of a
   section that only the appended `MORE.INF` has; and an install from a
   disk whose [SourceDisksNames] line gives it a folder (`\sub`) and
   whose file's [SourceDisksFiles] line gives a subfolder (`inner`).

SetupSetDirectoryIdA(inf, 0, NULL), which the SDK says clears an INF's
folder ids, didn't return on Windows 98 SE when an earlier version of
the probe called it at the end, so the probe leaves it out (#4570).

The probe logs paths, numbers and its own text: Windows' own text
stays out of the log.

`build.cmd` builds `SAPROBE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of a fresh
installed disk image. The program ran from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, and that of the
built-in Windows on the same files, from a build of the branch, is
`results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-setupapi -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-setupapi/saprobe.exe='C:\SAPROBE\SAPROBE.EXE' \
    --run 'C:\SAPROBE\SAPROBE.EXE' --log 'C:\SAPROBE\SAPROBE.TXT' --done done \
    --out fixtures/probe-setupapi/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-setupapi/results-rust-dos.txt
```

## What it shows

- An INF without a folder in its name that is only in the probe's
  folder isn't found: SetupOpenInfFileA fails with error 2, as for a
  file that isn't there, and leaves the error line as it was. (The
  probe doesn't set the current folder, so this doesn't show whether
  it is searched.)
- A line's fields are its values, the key aside: field 0 is the key,
  and a line without one has no field 0. Reading a field that isn't
  there fails with the last error 0. Quotes go, with the commas and
  spaces in them kept; spaces around a field go. `%name%` is the
  string, `%11%` the system folder, `%1%` the INF's folder, `%%` a
  `%`; an unknown `%name%`, and `%49000%` before a program sets it,
  stay as they are. The text of a line is its fields joined by commas.
- Keys match whatever their case. A section that isn't there and an
  empty one fail alike with ERROR_LINE_NOT_FOUND (E0000102h), as does
  a line past the last.
- A buffer too small fails with ERROR_INSUFFICIENT_BUFFER, gives the
  size and leaves the buffer as it was; no buffer gives the size and
  succeeds.
- SetupSetDirectoryIdA takes 49000 and fails with
  ERROR_INVALID_PARAMETER for 5.
- SetupOpenAppendInfFileA with no name fails with ERROR_INVALID_DATA
  when the INF has no LayoutFile, and with error 2 for a file that
  isn't there. A section both files have is the first file's lines,
  then the second's, whose line numbers start again at 0.
- A copy is queued whether or not its source is there. The commit
  notifies the queue's start (0, 0 with no owner window), the copy
  queue's start (0, the number of copies), the source disk once, with
  the first file's name, then for each file its start, an error with the
  code for one that isn't there, and its end (with error 0 after a
  skip), then the copy queue's end and the queue's end (1, 0). The
  default callback answers 1 to the starts and to a disk whose file is
  there. For a file's end and the queue's end it returned 760D80h in
  this run, where the built-in one returns 1; the commit went on the
  same way after either. An empty queue's commit succeeds and notifies
  nothing.
- A disk skipped at its first file is asked for again at its next
  one, which is copied. A source that isn't there but is under its
  compressed name is copied from that name (the copy's notices give
  it) and expanded. An install finds its section, its CopyFiles section
  and [DestinationDirs] in an appended INF, and a disk's folder and a
  file's subfolder make the folder the disk is asked for in
  (`C:\SAPROBE\sub\inner`) and the file is copied from.
- SetupInstallFromInfSectionA takes the flags 1 to 10h and fails with
  ERROR_INVALID_FLAGS for any other. A section that isn't there
  installs nothing and succeeds. The registry part leaves the value
  that both AddReg and DelReg name (the key wasn't there before, so
  this doesn't show whether DelReg ran), and the file part copies
  through the callback as a commit does, with one copy.

The built-in Windows differs where the default callback would ask the
user: Windows asks for a disk whose file isn't there and what to do
about a copy that failed, in dialog boxes (the SDK's "About the Default
Queue Callback Routine" and SPFILENOTIFY_COPYERROR pages; the probe's
callback answers those itself, so it doesn't show them), where the
built-in one skips the file and writes so in its log. It shows no
progress messages either, which SetupInitDefaultQueueCallbackEx's page
says Windows' shows unless the program gives INVALID_HANDLE_VALUE.
