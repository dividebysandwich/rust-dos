# MSVCRT.DLL and the unhandled exception filter

What Windows 98 SE's MSVCRT.DLL does with the process's unhandled
exception filter when it loads after the program has set one. The
built-in MSVCRT.DLL put its filter in place only when the process had
none, so a program that set a filter and then loaded MSVCRT.DLL, by name
or through a DLL that imports it, kept its own filter in place, where on
Windows 98 SE SetUnhandledExceptionFilter returns MSVCRT's after that.
Devastation's start-up reads that filter back. None of the game's own
modules imports MSVCRT.DLL: on Windows 98 SE it comes with the system's
DLLs (DirectX 9.0c's QUARTZ.DLL imports it), so on the built-in Windows
it comes only where the built-in system DLLs load what theirs import
(#4104).

`crtuef.c` sets its own filter, loads MSVCRT.DLL with LoadLibrary,
reads the filter in place with SetUnhandledExceptionFilter(NULL), puts
that one back, and writes to address 0 with no handler. Its filter
logs the exception's code and shuts Windows down. It writes
`C:\CRTUEF\CRTUEF.TXT` as it goes.

Build it with MinGW:

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows crtuef.c -o CRTUEF.EXE \
    -lkernel32 -luser32
```

## The run

`results-win98se-86box.txt`: Windows 98 SE with DirectX 9.0c in 86Box,
on `tools/guest_probe.py`'s standard machine:

```sh
python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put 'CRTUEF.EXE=C:\CRTUEF\CRTUEF.EXE' --run 'C:\CRTUEF\CRTUEF.EXE' \
    --log 'C:\CRTUEF\CRTUEF.TXT' --done done --settle 60 \
    --out fixtures/probe-msvcrt-filter/results-win98se-86box.txt
```

## Results

- Loading MSVCRT.DLL puts MSVCRT's filter (7800B322, in MSVCRT.DLL at
  78000000) in place of the program's.
- For an access violation, MSVCRT's filter calls the filter that was in
  place before MSVCRT.DLL loaded: the program's filter got code
  C0000005.

## More steps: CRTDLL.DLL, detach, other exceptions

`crtuef2.c` sets filter A, loads CRTDLL.DLL and reads the filter back.
It then loads MSVCRT.DLL after setting A, sets B and frees MSVCRT.DLL,
and again without B, reading the filter after each FreeLibrary. Last,
with MSVCRT.DLL loaded after A, it calls MSVCRT's filter directly with
records it builds, A returning a different value each time. It writes
`C:\CRTUEF\CRTUEF2.TXT`. Build and run it as above, with `crtuef2.c`,
`CRTUEF2.EXE` and that log; `results2-win98se-86box.txt` is its run.

- CRTDLL.DLL is a runtime of its own: loading it brings no MSVCRT.DLL
  and leaves the program's filter in place.
- MSVCRT.DLL's last FreeLibrary puts back the filter there was before
  it loaded, A, even when the program had set B after the load.
- MSVCRT's filter calls A for an access violation, an integer divide
  by zero (C0000094), a code of the program's own (E0001234), and
  records with the C++ code (E06D7363) but two parameters or another
  magic number, and returns what A returns: -1, 0 or 1.

## CRTDLL.DLL without a filter, MSVCRT.DLL after it, the older runtimes

`crtuef3.c` covers what `crtuef2.c` leaves out. It writes
`C:\CRTUEF\CRTUEF3.TXT`; build and run it as above, with `crtuef3.c`,
`CRTUEF3.EXE` and that log. `results3-win98se-86box.txt` is its run.

- With no filter set, loading CRTDLL.DLL and looking up its malloc set
  none (step 5), and a filter B that the program sets while CRTDLL.DLL
  is loaded stays in place after its FreeLibrary.
- After filter A and CRTDLL.DLL with its malloc looked up, loading
  MSVCRT.DLL puts MSVCRT's filter in place (step 6). Freeing both
  leaves A in place.
- MSVCRT20.DLL and MSVCRT40.DLL are runtimes of their own: neither
  brings MSVCRT.DLL, and each puts its own filter (7FC39E61 and
  796692E0, inside each) in place of A (steps 7 and 8). That filter
  stays in place after their FreeLibrary.
- MSVCRT.DLL loaded as data leaves A in place (step 9).
