# CoFileTimeNow on Windows 98 SE

Command & Conquer: Tiberian Sun saves its games as docfiles and calls
OLE32's CoFileTimeNow when it writes one. This probe asks Windows 98 SE
what CoFileTimeNow returns, whether it needs CoInitialize, and whether
the time it writes is the system time in UTC.

`cofile.c` logs to `C:\COFILE\RESULTS.TXT`, once before CoInitialize
(`uninit`) and once after it (`init`):

- `result`: what CoFileTimeNow returns.
- `written`: 1 when it changed the FILETIME, which the probe filled
  with A5h first.
- `in range`: 1 when the time lies between what
  GetSystemTimeAsFileTime gives just before and just after the call.
- `local differs`: 1 when FileTimeToLocalFileTime moves the time, so
  that local time is somewhere else and `in range` tells UTC from it.

`build.cmd` builds `COFILE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`results-win98se.txt`: Windows 98 SE 4.10.2222 A, installed on a disk
image and booted on rust-dos's emulated PC (`machine=svga_s3`,
`cpu=pentium_ii`, 128 MB, `boot -l C`), so that Windows' own OLE32
answers the call, with its time zone set to Pacific Time. `COFILE.EXE`
was copied into the image's `C:\PRB` and started from the Run dialog.
The results are transcribed from Notepad.

Nothing in the log changes between runs.

## Results

CoFileTimeNow returns S_OK with and without CoInitialize, and writes
the system time in UTC: between GetSystemTimeAsFileTime's before and
after, where local time is elsewhere.
