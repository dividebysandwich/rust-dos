# A GUI program's standard handles

What Windows 98 SE gives a GUI program for its standard input, output
and error, and what MSVCRT.DLL makes of them. The built-in Windows gave
every program DOS's handles 0, 1 and 2, so a GUI program found three
character devices where on Windows 98 SE it finds none.

`std.c` is a GUI program. It logs GetStartupInfoA's flags and handles,
GetStdHandle's result, last error and GetFileType for -10, -11 and -12,
then loads MSVCRT.DLL and logs `_get_osfhandle`, the handle and flags in
`__pioinfo`'s entries for descriptors 0 to 2, and what `_write` to
descriptor 1 returns, with errno. It runs twice: started by the shell
(WIN.INI's `run=` line), and from a DOS box, by `GO.BAT`, which the first
run starts with WinExec. It appends to `C:\STD\STD.TXT`.

Build it with MinGW:

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror \
    -Wno-cast-function-type -Os -nostdlib -Wl,--entry,_entry \
    -Wl,--subsystem,windows std.c -o STD.EXE -lkernel32 -luser32
```

## The run

`results-win98se-86box.txt`: Windows 98 SE with DirectX 9.0c in 86Box,
on `tools/guest_probe.py`'s standard machine:

```sh
python tools/guest_probe.py --kind windows --image w98se-dx9c.img \
    --put 'STD.EXE=C:\STD\STD.EXE' --put 'GO.BAT=C:\STD\GO.BAT' \
    --run 'C:\STD\STD.EXE' --log 'C:\STD\STD.TXT' --done done \
    --settle 60 --out fixtures/probe-gui-std-handles/results-win98se-86box.txt
```

## Results

- Started either way, the program has no standard handles: GetStdHandle
  returns INVALID_HANDLE_VALUE with ERROR_INVALID_HANDLE (6), and
  GetFileType of it 0 (FILE_TYPE_UNKNOWN).
- STARTUPINFO's flags don't have STARTF_USESTDHANDLES (100h) either way.
  Started by the shell, the flags are 1 and its three handles 0. Started
  from the DOS box, the flags are 401h, hStdInput and hStdError are 0,
  and hStdOutput is 11A2h, which isn't a standard handle: GetStdHandle
  doesn't give it.
- MSVCRT.DLL gives descriptors 0 to 2 the handle INVALID_HANDLE_VALUE,
  open as a text device (flags C1), so `_write` to descriptor 1 returns
  -1 with errno EBADF (9).
