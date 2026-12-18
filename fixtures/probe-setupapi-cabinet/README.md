# Windows 98 SE's SetupIterateCabinetA and SetupGetInfInformationA

This probe is for DirectX 9.0c's setup (October 2006 redistributable,
#2830). Its DSETUP32.DLL loads SETUPAPI.DLL and looks up, beside the
functions [probe-setupapi](../probe-setupapi) covers,
SetupIterateCabinetA and SetupGetInfInformationA. Without
SetupIterateCabinetA it gives up SETUPAPI and ends the install with
"An internal system error occurred". It extracts its own cabinets with
it, and asks for the information of the INF files it opens. The probe
asks Windows 98 SE what the two functions do.

`setupcab.c` writes two cabinets of its own (`cabs.h`, made by
`mkcab.py` with makecab.exe from the probe's own text: `ZIP.CAB`, MSZIP,
with SMALL.TXT of 28 bytes and BIG.TXT of 103982, which takes four
blocks, and `STORED.CAB`, SMALL.TXT not compressed) and two INF files
to `C:\SACAB`, and logs to `C:\SACAB\SACAB.TXT`:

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
   letter as the letter.

A callback that answered FILEEXTRACTED with ERROR_ACCESS_DENIED left
SetupIterateCabinetA running for the probe's 10 minutes in an earlier
run, so the probe doesn't do that.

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
  target, the cabinet's path as the source, error 0, Flags 30h (the SDK
  gives them no meaning here) and 0 as the second parameter.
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

The two logs differ in three places, none of them SETUPAPI's: the
extracted files' times (above); the INF files' FILETIME, which is when
the probe wrote them; and the cabinet named without its folder. That one
is found in the current directory on both, but a program started from
`WIN.INI`'s `run=` line gets its own folder as the current directory on
Windows 98 SE and `C:\` on the built-in Windows (#4591).
