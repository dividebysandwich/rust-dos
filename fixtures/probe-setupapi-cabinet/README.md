# Windows 98 SE's SetupIterateCabinetA and SetupGetInfInformationA

This probe is for DirectX 9.0c's setup (October 2006 redistributable,
#2830). Its DSETUP32.DLL loads SETUPAPI.DLL and looks up, beside the
functions [probe-setupapi](../probe-setupapi) covers,
SetupIterateCabinetA and SetupGetInfInformationA. Without
SetupIterateCabinetA it gives up SETUPAPI and ends the install with
"An internal system error occurred". It extracts its own cabinets with
it, and asks for the information of the INF files it opens. The probe
asks Windows 98 SE what the two functions do.

`setupcab.c` writes cabinets of its own (`cabs.h`, made by `mkcab.py`
with makecab.exe from the probe's own text: `ZIP.CAB`, MSZIP, with
SMALL.TXT of 28 bytes and BIG.TXT of 103982, which takes four blocks,
`STORED.CAB`, SMALL.TXT not compressed, and `LZX.CAB`, both files in
LZX) and INF files to `C:\SACAB`, and logs to `C:\SACAB\SACAB.TXT`:

1. SetupIterateCabinetA of `ZIP.CAB` with a callback that logs each
   notification, its structure and its second parameter, and answers
   FILEOP_DOIT with a target in a folder of its own; then the size, the
   sum of the bytes, the attributes and the local DOS time of each file
   it got. The same with the callback skipping SMALL.TXT, aborting at
   BIG.TXT with an error of its own in Win32Error (1234h), and answering
   CABINETINFO with ERROR_ACCESS_DENIED;
2. the same of `STORED.CAB`, of `ZIP.CAB` with targets in a folder that
   isn't there, of a cabinet that isn't there, of a file that isn't a
   cabinet, and of `ZIP.CAB` by its name without its folder, after the
   current directory;
3. SetupGetInfInformationA of an open INF (INFINFO_INF_SPEC_IS_HINF)
   without a buffer, with one, with one too small and with a size of 0;
   of the INF by its full path (INFINFO_INF_NAME_IS_ABSOLUTE), of one
   that isn't there, with INFINFO_DEFAULT_SEARCH by its full path and by
   its name, and with a search that isn't one (9); of a second INF with
   another [Version], and of the first with the second appended. It logs
   the style, the count and the bytes after them, a byte that is a
   letter as the letter;
4. a copy of `ZIP.CAB` whose SMALL.TXT has the attributes 21h
   (read-only); `STORED.CAB` extracted over a file of step 1, then over
   it once it is read-only; a callback that gives no target (and logs
   the first bytes of the name buffer as Windows gave it), one that
   answers FILEINCABINET with 5, which is no FILEOP_ value, and one
   that aborts with Win32Error left at 0;
5. `LZX.CAB`, a copy of `ZIP.CAB` with its first block's checksum
   changed, one cut to 20 bytes, and `ZIP.CAB` in a folder that isn't
   there;
6. SetupGetInfInformationA of `VER.INF`, whose [Version] has a line of
   several fields, one without a key, a folder's number, a string no
   [Strings] gives and one only `INFO.INF` gives, alone and with
   `INFO.INF` appended; and searches 3 (INFINFO_DEFAULT_SEARCH), 4
   (INFINFO_REVERSE_DEFAULT_SEARCH) and 5 (INFINFO_INF_PATH_LIST_SEARCH)
   for an INF in `C:\WINDOWS\INF` and one in `C:\WINDOWS\SYSTEM`, by
   name and (for search 3) by the full path;
7. last, `ZIP.CAB` with a callback that answers the first
   FILEEXTRACTED with ERROR_ACCESS_DENIED and the others with
   NO_ERROR, while a thread waits 60 seconds and then logs how far the
   iteration got and ends the probe.

The probe logs paths, numbers and its own text: Windows' own text stays
out of the log. `build.cmd` builds `SACAB.EXE` with Visual Studio
2019's compiler (14.29) in an x86 developer command prompt, without the
C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of a fresh
installed disk image. The program ran from the `run=` line of
`WIN.INI`. Its log is `results-win98se-86box.txt`, and that of the
built-in Windows, from a build of the branch, is `results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-setupapi-cabinet -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-setupapi-cabinet/sacab.exe='C:\SACAB\SACAB.EXE' \
    --run 'C:\SACAB\SACAB.EXE' --log 'C:\SACAB\SACAB.TXT' --done done \
    --out fixtures/probe-setupapi-cabinet/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-setupapi-cabinet/results-rust-dos.txt
```

## What it shows

- The callback first hears CABINETINFO, with the cabinet's folder and
  its backslash (nothing for a name without a folder), the next
  cabinet's name and disk (empty), the set's id and the cabinet's number
  in it, and 0 as the second parameter. Then for each file
  FILEINCABINET, with its name, size, DOS date, time and attributes as
  the cabinet has them and Win32Error 0, and the cabinet's path as the
  program gave it as the second parameter. For a file the callback
  answers FILEOP_DOIT with a target, FILEEXTRACTED follows, with that
  target, the cabinet's path as the source, error 0, Flags that change
  from run to run (30h, 34h: the SDK gives them no meaning here, and
  the built-in one writes 30h) and 0 as the second parameter.
- FILEOP_SKIP goes on to the next file with nothing extracted.
  FILEOP_ABORT ends the iteration, which returns FALSE with the
  callback's Win32Error as the last error. An error answered to
  CABINETINFO ends it the same way, with that error.
- A target in a folder that isn't there ends the iteration with
  ERROR_PATH_NOT_FOUND, without FILEEXTRACTED. A cabinet that isn't
  there fails with ERROR_FILE_NOT_FOUND, and a file that isn't a
  cabinet with ERROR_INVALID_DATA, with no notification. A whole
  iteration returns TRUE with the last error 0.
- The files come out whole, from the stored folder and across MSZIP's
  blocks, with the attributes 20h. Their local time read back is 8
  hours before the cabinet's, which fits Windows 98 SE taking the
  cabinet's time as UTC on the image's time zone, Pacific, the one its
  setup picks unless told otherwise; the probe doesn't show more. The
  built-in Windows has no time zone, so the file gets the cabinet's
  time.
- SetupGetInfInformationA gives the style 2 (INF_STYLE_WIN4) and the
  number of INF files, then one entry for each: the offset of the next
  entry from the structure's start (0 for the last), the file's time as
  a FILETIME, the number of lines of its [Version] section, the size of
  its path with its zero, the size of the lines' text, the entry's
  size, the path, and each line's key and value, each with its zero,
  with the INF's strings put in (`Provider=%P%` gives `Probe`).
- Without a buffer it gives the size and succeeds; a buffer too small,
  or a size of 0, fails with ERROR_INSUFFICIENT_BUFFER and gives the
  size. Through a handle the last error is left as it was; by a full
  path it is set to 0. A file that isn't there fails with
  ERROR_FILE_NOT_FOUND. INFINFO_DEFAULT_SEARCH didn't find the INF by
  its name, which isn't in Windows' INF folder, nor by its full path,
  and fails with ERROR_FILE_NOT_FOUND. An unknown search fails with
  ERROR_INVALID_PARAMETER.

The built-in Windows differs where a callback answers FILEEXTRACTED
with an error: it ends the iteration with that error, as the SDK's
SetupIterateCabinet page says, where Windows 98 SE didn't return.

The second round of the probe (steps 4 to 7) shows:

- A file comes out with the attributes 20h for the two values the probe
  gave it, 20h and 21h. A file that is there is opened for writing (the
  probe's was the same file, so whether a longer one is cut short isn't
  shown); a read-only one ends the iteration with ERROR_ACCESS_DENIED,
  unchanged and without FILEEXTRACTED.
- Windows 98 SE doesn't clear the name buffer before FILEINCABINET. A
  callback that leaves it as it was ends the iteration with
  ERROR_FILE_NOT_FOUND; the buffer then held three bytes left from the
  stack, so that is a relative name that isn't there, and what an empty
  name or a relative name of a file that can be made does isn't shown. The
  built-in one clears it, ends the same way when it holds no name, and
  writes a relative name into the current directory.
- An answer to FILEINCABINET that is no FILEOP_ value extracts nothing,
  and the iteration returns TRUE with the last error 0. FILEOP_ABORT
  with Win32Error left at 0 also returns TRUE with the last error 0.
  The cabinet had one file, so whether either goes on to the next isn't
  shown; the built-in one goes on after the first and ends after the
  second.
- A file of the LZX cabinet (a window of 2^18 bytes; other windows and
  Quantum weren't probed), and one in a folder whose first block's
  checksum is wrong, isn't written: the callback hears FILEEXTRACTED with
  ERROR_INVALID_DATA in Win32Error (and Flags that look like what was on
  the stack), and the iteration then ends with ERROR_INVALID_DATA. A
  cabinet cut inside its header fails with ERROR_INVALID_DATA before any
  notification, and one in a folder that isn't there with
  ERROR_FILE_NOT_FOUND. Where a later block's checksum is wrong, a
  checksum of 0, data blocks with a reserve and a cabinet cut inside its
  data weren't probed; the built-in one expands the whole folder before
  the first file, skips a sum of 0 and leaves the reserve out of the sum.
- SP_INF_INFORMATION's [Version] text has the lines with a key only, and
  of each value its first field: `DriverVer = 07/01/2001, 5.1.0` gives
  `07/01/2001`. A folder's number is put in (`%10%\X` gives
  `C:\WINDOWS\X`; the other numbers weren't probed), and a string that the
  INF file itself doesn't give stays as it is, even one that an appended
  INF gives.
- Searches 3 and 4 find an INF by its name in Windows' INF folder and in
  the system folder; search 5 in the INF folder, which is what DevicePath
  holds by default (the SDK says search 5 reads DevicePath's folders; the
  probe didn't change it). No name was in both folders, so the order of
  search 4, which the SDK gives as the reverse of search 3's, wasn't
  shown; the built-in one tries the INF folder first for both. Search 3
  doesn't find one by its full path, even into the INF folder; searches 4
  and 5 with a path, and names with `/` or `:`, weren't probed, and the
  built-in one fails them all with ERROR_FILE_NOT_FOUND.
- The callback that answered FILEEXTRACTED with an error didn't get
  another notification, and SetupIterateCabinetA hadn't returned 60
  seconds later. Its Flags were 34h there, where every other
  FILEEXTRACTED gave 30h.

The two logs differ in these places:

- the extracted files' times (above), and the INF files' FILETIME, which
  is when the probe wrote them;
- the cabinet named without its folder, which is found in the current
  directory on both, but a program started from `WIN.INI`'s `run=` line
  gets its own folder as the current directory on Windows 98 SE and `C:\`
  on the built-in Windows (#4591);
- the name buffer, which the built-in Windows clears, and FILEEXTRACTED's
  Flags, which are always 30h there;
- the attributes of the file the probe made read-only, which keep the
  archive bit on the built-in Windows (SetFileAttributesA, #4603);
- the searches for the INF in `C:\WINDOWS\INF`, which the built-in Windows
  doesn't find, it seems because the file the probe writes there
  doesn't stay; the probe doesn't check its writes (#4604);
- the callback that answers FILEEXTRACTED with an error: the built-in
  iteration ends with that error, as the SDK's SetupIterateCabinet page
  says, where Windows 98 SE's didn't return.
