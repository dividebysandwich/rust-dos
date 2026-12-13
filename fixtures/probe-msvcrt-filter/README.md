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
