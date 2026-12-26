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
- `null result`, `read-only result`: what CoFileTimeNow returns for a
  null pointer, and for one to a page that VirtualAlloc made
  read-only (`read-only page` is 1 when it made one).

`build.cmd` builds `COFILE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`results-win98se-86box.txt`: Windows 98 SE in 86Box, on the standard
machine of `docs/guest-probes.md`, with its time zone away from UTC,
run with:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-win32-co-file-time-now/cofile.exe='C:\PRB\COFILE.EXE' \
    --run 'C:\PRB\COFILE.EXE' --log 'C:\COFILE\RESULTS.TXT' --done done \
    --out fixtures/probe-win32-co-file-time-now/results-win98se-86box.txt
```

Nothing in the log changes between runs.

## Results

CoFileTimeNow returns S_OK with and without CoInitialize, and writes
the system time in UTC: between GetSystemTimeAsFileTime's before and
after, where local time is elsewhere. For a null pointer, and for a
pointer to a page it can't write, it returns E_INVALIDARG (80070057).
