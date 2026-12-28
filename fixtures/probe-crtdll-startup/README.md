# CRTDLL.DLL's startup names and the older `__try` frames

What Windows 98 SE's CRTDLL.DLL has under its own names, and what
`_except_handler2` does in CRTDLL.DLL, MSVCRT20.DLL and MSVCRT40.DLL.
MSVCRT.DLL exports it too, at ordinal 202. DirectX 1's DXSETUP.EXE and
DirectPlay 5's KILLSVR.EXE (#2593, #3012) import both from CRTDLL.DLL.

`crtold.c` starts itself again for each part, so that every runtime is
fresh, and writes `C:\PRB\CRTOLD.TXT`:

- the `_dll` variables before and after `__GetMainArgs`, next to
  MSVCRT.DLL's variables of the same meaning, and what `_fmode_dll` does;
- `__GetMainArgs` with and without wildcards, and MSVCRT.DLL's
  `__getmainargs` and `__wgetmainargs` with them;
- the bytes `_stat` and `_fstat` write into a buffer of CCh;
- `_except_handler2` with a frame laid out as the compiler's code has it,
  every filter, `__finally` block and handler logging the registers and
  the frame: nested levels and frames, filter results of 1, 2, 0, -1 and
  -5, a noncontinuable exception, faults in a filter and in a `__finally`
  block, an exception in a handler, `_local_unwind2`, `_global_unwind2`,
  `longjmp`, and calls of the handler itself with chosen flags.

`build.sh` builds it with MinGW-w64. The run, on `tools/guest_probe.py`'s
standard machine with Windows 98 SE in 86Box:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'CRTOLD.EXE=C:\PRB\CRTOLD.EXE' --run 'C:\PRB\CRTOLD.EXE' \
    --log 'C:\PRB\CRTOLD.TXT' --done done \
    --out fixtures/probe-crtdll-startup/results-win98se-86box.txt
```

## Results

- The variables hold what MSVCRT.DLL's do. MSVCRT.DLL lacks eight:
  `_osmajor_dll` 4, `_osminor_dll` 0Ah and `_osversion_dll` 0A04h
  (GetVersion's low word), `_basemajor_dll` C0h, `_baseminor_dll` 0 and
  `_baseversion_dll` C000h (its high word), `_cpumode_dll` 2 and
  `_osmode_dll` 2. `_aexit_rtn_dll` points to `_exit`.
- `__argc_dll`, `__argv_dll` and `_pgmptr_dll` are 0 until
  `__GetMainArgs` runs. It has no result: EAX holds its third argument.
- With wildcards on, an argument with `*` or `?` gives way to what it
  finds, sorted without regard to case, directories and hidden files too,
  each after the argument's own path (`C:`, `C:/PRB/`). One that finds
  nothing or has any part in quotes stays. MSVCRT.DLL's `__getmainargs`
  does the same, and its `__wgetmainargs` leaves every wildcard.
- `struct _stat` is 32 bytes: st_dev, st_ino, st_mode, st_nlink, st_uid,
  st_gid and st_rdev of 16 bits each, two bytes that stay as they were,
  and st_size, st_atime, st_mtime and st_ctime of 32 bits.
- `_except_handler2` behaves the same in all four runtimes. The frame's
  words are the next frame, the handler, the scope table, the level, the
  function's EBP and the exception's pointers. Filters and blocks get the
  EBP from the frame. Filters run from the inner level out; after one
  gives more than 0, the frames above unwind, then this frame's
  `__finally` blocks, each with the level already the enclosing one, and
  the handler runs with the level of the enclosing `__try`.
  A filter that gives less than 0 lets the program go on, and after a
  noncontinuable exception that raises C0000025h.
- `_local_unwind2` runs the blocks with its caller's EBP, so it serves
  the frames of `_except_handler2` and `_except_handler3` alike, and
  `longjmp` with the EBP of the function that called `_setjmp`.

## What the built-in Windows does otherwise

CRTDLL.DLL shares MSVCRT.DLL's variables there, so `__argc_dll`,
`__argv_dll` and `_pgmptr_dll` have their values before `__GetMainArgs`,
and a change of `_aexit_rtn_dll` has no effect. Its character table has
the bits of MSVCRT.DLL's, 100h for letters and 40h for a tab, which
CRTDLL.DLL's lacks. CRTDLL.DLL also has `_except_handler3` there.

The probe on rust-dos gives the same log for the older frames in all four
runtimes, apart from EBX, ESI and EDI: Windows 98 SE calls filters, blocks
and handlers of an exception with 0 in them, the built-in Windows with
what they held. `_stat` gives the time of the last write for the last
access and for the creation, and a time for the root.
