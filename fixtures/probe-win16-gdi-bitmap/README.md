# Bitmaps in GDI's data segment, and LoadModule of a loaded library

What a Windows 3.1 program finds when it looks for a bitmap's bits in
GDI's own memory. The player of Hell Cab's animations (1993,
PACOPLAY.DLL) draws into them there. It gets the handle of GDI's data
segment by calling LoadModule for "GDI" with a parameter block, and goes
on from the bitmap's handle, an offset in that segment, to the bitmap's
object, its device BITMAP and bmBits.

`gdibits.c` calls LoadModule for system modules that are loaded, then
follows that way for five bitmaps, before and after SelectObject, and
draws into them with GDI and through bmBits. The logs are from Windows
for Workgroups 3.11 (`results-wfw311.txt`) and Windows 98 SE
(`results-win98se.txt`), both in 86Box on a desktop of 256 colours.

- **LoadModule** gives, on both, a handle of the library's data segment
  for GDI, USER, KERNEL and MMSYSTEM, by the module's name and for GDI by
  its file's name too. The module's usage grows by 1 (MMSYSTEM's by 2 on
  Windows 98 SE). A name that isn't there gives 2.
- **Windows for Workgroups 3.11** has the way to the bits in GDI's
  segment. bmBits is there once the bitmap is selected into a DC, and NULL
  before. GDI's drawing shows in the bits at once, and what is written to
  them shows in GetPixel and GetBitmapBits.
- **Windows 98 SE** doesn't: a bitmap's handle is past the end of the
  segment that LoadModule gives.

`loadlib.c` calls LoadModule, WinExec and INT 21h AH=4Bh for the names of
loaded libraries, its own LMDLL.DLL (`lmdll.c`) among them, and for the
paths of other files with such a name (`loadlib-wfw311.txt`,
`loadlib-win98se.txt`). Both systems do the same:

- All three look for a loaded library by the base name alone, whatever
  the folder and the extension are. `C:\LM\N\LMDLL.EXE`, another 16-bit
  program, gives LMDLL's instance and starts nothing. So do a Win32
  program and a DOS program of such a name, and a file that isn't there.
- Only WinExec of a .COM or .BAT file starts the DOS program all the same.
- The instance is the handle of the library's data segment. FreeLibrary,
  GetModuleUsage and GetModuleFileName take it for the library: the usage
  grows by 1, and FreeLibrary takes it back.
- All of the system's libraries have a data segment but WIN87EM, whose
  instance is its module's handle. (On Windows for Workgroups 3.11 SYSTEM
  has none either.)
- LoadModule of a DOS program with a name of its own gives 22 on Windows
  98 SE and 11 on Windows for Workgroups 3.11. rust-dos starts it.

So rust-dos gives every 16-bit program a loaded library's instance from
the three calls, and a program with the shim `Win31GdiHeap` a segment with
its bitmaps for GDI's (`src/win32/shims/win31/gdi_heap.rs`). There bmBits
is set before the bitmap is selected too.

LoadModule with a parameter block of a library that isn't loaded yet
wasn't measured (#1987).

The tests in `win16_gdi_heap_tests` do what PACOPLAY.DLL does, and check
LoadModule's answer. `win_exec_of_a_loaded_librarys_name_gives_its_instance`
checks WinExec's.

## Running it

`build.sh` needs OpenWatcom. `$root` is the checkout, `$box` 86Box's
executable, `$image` a Windows 98 SE image and `$machine` a Windows for
Workgroups 3.11 machine as `fixtures/probe-gdi-blit/README.md` describes.
The paths have to be absolute. For the second command, copy `gdibits.exe`
as `GDIBITS.EXE` next to `run_board.py`, which writes `results/wfw.txt`
there. `loadlib.exe` runs in the same way and writes `C:\LOADLIB.TXT`. It
needs `lmdll.dll` as `C:\LMDLL.DLL`: another `--put`, or for the second
command another entry in `run_board.py`'s `puts`.

```sh
rust-dos-lock shared --name gdibits -- python "$root/tools/guest_probe.py" \
  --kind windows --image "$image" --86box "$box" \
  --put "$PWD/gdibits.exe=C:\\GDIBITS.EXE" --run 'C:\GDIBITS.EXE' \
  --log 'C:\GDIBITS.TXT' --done done --work "$PWD/work" \
  --out "$PWD/results-win98se.txt"
RUST_DOS_86BOX=$box PROBE_LOG=GDIBITS.TXT rust-dos-lock shared --name gdibits \
  -- python "$root/fixtures/probe-gdi-blit/run_board.py" wfw "$machine" GDIBITS 0
```
