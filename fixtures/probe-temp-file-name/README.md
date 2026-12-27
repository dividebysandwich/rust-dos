# Temporary files and opens of a file in use on Windows 98 SE

This probe was for #5529: the setup of Chrome: SpecForce (InstallShield
with Windows Installer) stopped with "Error 1711", because
GetTempFileNameA gave up at a number whose file was still open. It asks
Windows 98 SE which error CreateFileA gives for a file that is there,
closed or in use, and whether GetTempFileNameA goes past such files.

`tmpnam.c` logs to `C:\TMPNAM\TMPNAM.TXT`:

- CreateFileA of a file with each disposition and several accesses and
  sharing modes, with the last error set to 48879 before each call. The
  file is closed, held open in three ways, read-only, read-only and held
  open, a directory, the running program's own, and that of a DLL the
  program has loaded (`d.c`), also read-only (`D2.DLL`, a copy). For the
  files in use it also calls `_lopen` and OpenFile, and for the held and
  the read-only ones `_lcreat` and OpenFile with OF_CREATE.
- The same opens of the file of a DLL loaded as data alone
  (LOAD_LIBRARY_AS_DATAFILE), a copy of Windows' VERSION.DLL.
- CopyFileA onto a file that isn't there, closed, or held open, and onto
  a read-only file, closed or held open. SetFileAttributesA of a file
  that is held open.
- GetTempFileNameA with a number whose file is held open, and in a folder
  that isn't there.
- GetTempFileNameA with 0, 300 times in a row, with each file held open
  without sharing and then with each closed: how many calls failed, and
  how many gave the number after the one before.
- GetTempFileNameA with 0 four times, after the files of the 400 numbers
  that follow an earlier call's were made, closed and then held open.

`build.cmd` builds `TMPNAM.EXE` and `D.DLL` with Visual Studio 2019's
compiler (14.29) in an x86 developer command prompt, without the C
runtime.

## The run

`results-win98se-86box.txt` is the log from Windows 98 SE (GetVersion
C0000A04) in 86Box 6.0, on the standard machine of
[guest-probes.md](../../docs/guest-probes.md):

```
rust-dos-lock shared --name guest-probe-tmpnam -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-temp-file-name/tmpnam.exe='C:\TMPNAM\TMPNAM.EXE' \
    --put fixtures/probe-temp-file-name/d.dll='C:\TMPNAM\D.DLL' \
    --put fixtures/probe-temp-file-name/d.dll='C:\TMPNAM\D2.DLL' \
    --run 'C:\TMPNAM\TMPNAM.EXE' --log 'C:\TMPNAM\TMPNAM.TXT' --done done \
    --out fixtures/probe-temp-file-name/results-win98se-86box.txt
```

The numbers that GetTempFileNameA gives and the times change from one run
to the next, and so does the count of calls in one tick.

## What it shows

- CREATE_NEW fails with 80 (ERROR_FILE_EXISTS) for a file that is there,
  whether it is closed, open, read-only, a running program's or a loaded
  DLL's, and whatever the access and sharing asked for. For a directory
  it fails with 5.
- A read-only file can't be opened for writing or emptied: 5
  (ERROR_ACCESS_DENIED), also while it is open without sharing. Opens
  that only read it then fail with 32 (ERROR_SHARING_VIOLATION).
- The file of a running program or a loaded DLL opens for reading, or with
  no access asked for, when the open shares reading, and otherwise fails
  with 32. `_lopen` and OpenFile open it for reading in compatibility
  mode, and `_lopen` fails with 32 to write to it, or with 5 when it is
  read-only. A DLL loaded as data counts too.
- CopyFileA fails with 5 onto a read-only file, open or not, and with 32
  onto another file that is held open without sharing. When it succeeds,
  it sets the last error to 0. `_lcreat` of a file that was there sets it
  to 183 (ERROR_ALREADY_EXISTS).
- CREATE_NEW and TRUNCATE_EXISTING leave the last error as it was when
  they succeed.
- GetTempFileNameA with 0 never failed. Each of the 299 calls after the
  first gave the number after the one before, with the files open or
  closed, and it went past all 400 files made ahead of it.
- On rust-dos before the fix (main at 35bc2a364), 295 of the 300 calls
  with the files held open failed.
