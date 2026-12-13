# A program's standard handles

What Windows 98 SE gives a program for its standard input, output and
error, by who started it, and what AllocConsole, FreeConsole,
SetStdHandle, GetStartupInfoA and MSVCRT.DLL make of them. The built-in
Windows gave every program DOS's handles 0, 1 and 2, so a GUI program
found three character devices where on Windows 98 SE it finds none.

`std.c` is a GUI program, and built with `-DCONSOLE` a console one,
STDC.EXE. Each run logs GetStartupInfoA's flags and handles, and for
-10, -11 and -12 GetStdHandle's result, the last error right after it
(set to 0 before) and GetFileType of the result. The shell starts it
(WIN.INI's `run=` line). That run also loads MSVCRT.DLL and logs
`_get_osfhandle`, the handle and flags in `__pioinfo`'s entries for
descriptors 0 to 2, and what `_write` to descriptor 1 returns, with
errno. Then it starts, one at a time, waiting for each:

- `child`: itself, with CreateProcessA and an empty STARTUPINFO.
- `gui-parent`: STDC.EXE the same way. It also calls AllocConsole,
  FreeConsole, GetStdHandle and AllocConsole again.
- `win16`: W16.EXE (`w16.c`), a Win16 program that starts STD.EXE with
  WinExec.
- `setnull`: itself, to call SetStdHandle(-11, NULL), then GetStdHandle
  and AllocConsole.
- `alloc`: itself, to call AllocConsole twice. It then starts
  `after-alloc`, itself with an empty STARTUPINFO, and `flag-bad`, itself
  with STARTF_USESTDHANDLES and NULL, INVALID_HANDLE_VALUE and 1234h for
  the three handles. Last it calls FreeConsole, GetStdHandle and
  AllocConsole again.

Last it starts `GO.BAT` in a DOS box, which runs it with its output
sent to a file (`redir`) and then plainly (`dos`). Those two log
MSVCRT.DLL's descriptors too. The `dos` run writes `done` and shuts
Windows down. All of them append to `C:\STD\STD.TXT`.

Build it with MinGW (CI's, `i686-w64-mingw32-gcc-win32` 10.3) and Open
Watcom C 2.0:

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror \
    -Wno-cast-function-type -Os -nostdlib -Wl,--entry,_entry \
    -Wl,--subsystem,windows std.c -o STD.EXE -lkernel32 -luser32
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror \
    -Wno-cast-function-type -Os -nostdlib -Wl,--entry,_entry \
    -DCONSOLE -Wl,--subsystem,console std.c -o STDC.EXE -lkernel32 -luser32
wcl -bt=windows -l=windows -zW -w4 w16.c
```

## The run

`results-win98se-86box.txt` is the whole log of one run of the files
built from this folder's source, on Windows 98 SE with DirectX 9.0c in
86Box, on `tools/guest_probe.py`'s standard machine:

```sh
python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put 'STD.EXE=C:\STD\STD.EXE' --put 'STDC.EXE=C:\STD\STDC.EXE' \
    --put 'W16.EXE=C:\STD\W16.EXE' --put 'GO.BAT=C:\STD\GO.BAT' \
    --run 'C:\STD\STD.EXE' --log 'C:\STD\STD.TXT' --done done \
    --settle 90 --out fixtures/probe-gui-std-handles/results-win98se-86box.txt
```

A child's lines come before the parent's lines about starting it,
since the parent logs after the child ends.

## Results

- A GUI program has no standard handles unless it was given them:
  GetStdHandle returns INVALID_HANDLE_VALUE and leaves the last error as
  it was (0), and GetFileType of it gives 0 (FILE_TYPE_UNKNOWN). That
  holds when the shell, a DOS box or a Win16 program started it, and
  when CreateProcessA started it without STARTF_USESTDHANDLES, from a
  parent with no handles or one with a console. It also holds with the
  flag and NULL, INVALID_HANDLE_VALUE or an unknown handle.
- Run from a DOS box with its output sent to a file, it has that file
  for standard output (handle C, GetFileType 1, FILE_TYPE_DISK) and no
  standard input or error. MSVCRT.DLL gives descriptor 1 that handle,
  open as a text file (flags 81), and `_write` to it works.
- A console program that a GUI program starts gets a console: handles
  8, C and 10, character devices (GetFileType 2).
- AllocConsole gives a GUI program the console's handles. With a
  console already, a GUI program's or a console program's, it fails with
  ERROR_INVALID_FUNCTION (1). After FreeConsole, GetStdHandle gives
  INVALID_HANDLE_VALUE for all three, and AllocConsole works again.
- SetStdHandle(-11, NULL) fails with ERROR_INVALID_HANDLE (6), and the
  handle stays as it was.
- GetStartupInfoA gives what the starter passed: 0 for the handles
  without STARTF_USESTDHANDLES, even after AllocConsole, and with it the
  values passed, those that aren't open included. Its flags are 1 when
  the shell or a Win16 program started the program, 0 from
  CreateProcessA with flags 0, and 401h from a DOS box, with
  hStdOutput 11A2h, which isn't a standard handle.
- MSVCRT.DLL gives a descriptor with no standard handle the handle
  INVALID_HANDLE_VALUE, open as a text device (flags C1), so `_write` to
  descriptor 1 returns -1 with errno EBADF (9).
