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
  `__getmainargs` and `__wgetmainargs` with them, one form of an argument
  in each process, several calls in a row, and a changed `_acmdln_dll`;
- the tables of characters of both, and `_amsg_exit` with a changed
  `_aexit_rtn_dll`;
- the bytes `_stat` and `_fstat` write into a buffer of CCh, for paths of
  many forms, a file with three different times and a device;
- the size a search gives for a directory: FindFirstFileA, and in a DOS
  program INT 21h with 4Eh and 714Eh;
- `_except_handler2` with a frame laid out as the compiler's code has it,
  every filter, `__finally` block and handler logging the registers and
  the frame: nested levels and frames, filter results of 1, 2, 0, -1 and
  -5, a noncontinuable exception, faults in a filter and in a `__finally`
  block, an exception in a handler, `_local_unwind2`, `_global_unwind2`,
  `longjmp` also from a deeper function and out of an inner frame, and
  calls of the handler itself with chosen flags;
- the main cases again with frames of `_except_handler3`, in the runtimes
  that have it.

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
  `_osmode_dll` 2. `_aexit_rtn_dll` points to `_exit`, and `_amsg_exit`
  calls what it points to, with 255.
- The tables of characters are the same in both, 81h for A and 28h for a
  tab, with nothing above 7Fh. The wide ones equal them.
- `__argc_dll`, `__argv_dll` and `_pgmptr_dll` are 0 until
  `__GetMainArgs` runs. It has no result: EAX holds its third argument.
- With wildcards on, an argument with `*` or `?` gives way to what it
  finds, sorted by name without regard to case, directories and hidden
  files too, each after the argument's own path (`C:`, `C:/PRB/`, `.\`).
  `.` and `..` don't come. One that finds nothing stays,
  and so does one that starts with a quote. Quotes further on, as in
  `QA"?".QQX`, change nothing. The last error is 18 after a search that
  finds files, and 3 after one with a wildcard in a folder's name.
  MSVCRT.DLL's `__getmainargs` does the
  same, and its `__wgetmainargs` leaves every wildcard.
- Each call splits the line again that `_acmdln_dll` points to, with the
  wildcards it is asked for.
- `struct _stat` is 32 bytes: st_dev, st_ino, st_mode, st_nlink, st_uid,
  st_gid and st_rdev of 16 bits each, two bytes that stay as they were,
  and st_size, st_atime, st_mtime and st_ctime of 32 bits. A root's times
  are FFFFFFFFh. The last access has a date and no time of day.
- A directory's size is 0 in all three searches.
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
  `longjmp` with the EBP of the function that called `_setjmp`, also
  when a deeper function or one in an inner frame jumps.
- `_except_handler3` runs its filters, blocks and handlers in the same
  order, with the levels and the EBP in the same way.
- EBX, ESI and EDI hold other values than the function's in filters,
  blocks and handlers of an exception.

## What the built-in Windows does otherwise

CRTDLL.DLL shares MSVCRT.DLL's variables and functions there. So:

- `__argc_dll`, `__argv_dll` and `_pgmptr_dll` have their values before
  `__GetMainArgs`;
- CRTDLL.DLL also has `_except_handler3`, and MSVCRT20.DLL `_setjmp3`;
- `_timezone_dll` and `_daylight_dll` are 0, as there are no time zones;
- `_open` starts at the handle 3, and `_fstat` gives a device's handle as
  st_dev. The probe's own process has no standard handles, so Windows
  starts at 0.

The built-in Windows keeps one time for a file, so `_stat` gives the last
write's for all three.

Some last errors differ: where `_stat` fails (3 for `SUB\`, where Windows
leaves 0), after `_stat("..")` for a root (as it was, where Windows leaves
2), and after `__wgetmainargs` (as it was, where Windows leaves 120). That
function's result is 0, where Windows leaves an address.

The `isw` functions don't follow the wide table: they take a tab as
printable and know Latin-1's letters. The probe doesn't call them.

EBX, ESI and EDI hold the function's values in filters, blocks and
handlers, and ESP too in a handler of `_except_handler3`, which loads it
itself. Everything else about the frames is as on Windows 98 SE in all
four runtimes.
