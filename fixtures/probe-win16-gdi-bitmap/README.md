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
- **Both systems** have the way to the bits in GDI's segment, with the
  same steps: the word at the bitmap's handle is the object's offset, the
  object has "KO" at +2 and the handle of its global block at +0Ah, and
  the block starts with the device BITMAP, whose bmBits is at +0Ah. bmBits
  is there once the bitmap is selected into a DC, and NULL before.
- **Windows for Workgroups 3.11:** GDI's drawing shows in the bits at
  once, and what is written to them shows in GetPixel and GetBitmapBits.
- **Windows 98 SE:** that holds for the monochrome bitmap and the colour
  bitmaps of 2 by 2 and 8 by 8. The lines of a colour bitmap are a multiple
  of 8 bytes apart there, which the word at +0Eh gives, more than
  bmWidthBytes for the narrow ones. GDI's drawing into the bitmaps of 13 by
  5 and 512 by 384 doesn't show in their bits, nor the bits in GetPixel. We
  take it that this machine's S3 driver draws those in video memory. Hell
  Cab's films show on it all the same.
- **The segment's limit** is 21FFFFh on Windows 98 SE, for GDI and USER,
  and 317Fh for GDI on Windows for Workgroups 3.11, whose segment grows.
  A 16-bit LSL gives only the low half.

`gdifull.c` makes bitmaps until it can't, once monochrome ones of 8 by 8
and once compatible ones of 32 by 32 (`full-win98se.txt`,
`full-wfw311.txt`). On both systems every bitmap has its object in the
segment, and the next one fails when it is full: after 1,273 bitmaps on
Windows 98 SE, and 1,357 and 1,364 on Windows for Workgroups 3.11.
Locking GDI's segment changes neither the free resources nor the free
memory.

`loadlib.c` calls LoadModule, WinExec and INT 21h AH=4Bh for the names of
loaded libraries, its own LMDLL.DLL (`lmdll.c`) among them, and for the
paths of other files with such a name (`loadlib-wfw311.txt`,
`loadlib-win98se.txt`). On Windows for Workgroups 3.11 the probe stops when
a DOS box starts for the batch file, so what follows it in the log is from
Windows 98 SE alone. Up to there both systems do the same:

- All three look for a loaded library by the base name alone, whatever
  the folder and the extension are. `C:\LM\N\LMDLL.EXE`, another 16-bit
  program, gives LMDLL's instance and starts nothing. So do USER.EXE by its
  path, a Win32 program (`lmpe.c`), a DOS program in an .EXE file and a file
  that isn't there.
- WinExec of a .BAT file starts it all the same, and on Windows 98 SE so do
  WinExec and AH=4Bh of a .COM, .BAT or .PIF file. LoadModule gives the
  library's instance for those too.
- The instance is the handle of the library's data segment. FreeLibrary,
  GetModuleUsage and GetModuleFileName take it for the library: the usage
  grows by 1, and FreeLibrary takes it back.
- LoadLibrary gives the same handle as LoadModule, with a parameter block
  and without one.
- All of the system's libraries have a data segment but WIN87EM, whose
  instance is its module's handle. (On Windows for Workgroups 3.11 SYSTEM
  has none either.)
- LoadModule of a DOS program with a name of its own gives 22 on Windows
  98 SE and 11 on Windows for Workgroups 3.11. rust-dos starts it.

So rust-dos gives every 16-bit program a loaded library's instance from
the three calls, and for GDI's it is a segment with the program's bitmaps
(`src/win32/shims/win31/gdi_heap.rs`). There bmBits is set before the
bitmap is selected too, the lines are bmWidthBytes apart, and all of GDI's
drawing shows in the bits, as on Windows for Workgroups 3.11. A bitmap that
the segment has no room for is made all the same, and isn't in it.

LoadModule with a parameter block of a library that isn't loaded yet
wasn't measured (#1987).

The tests in `win16_gdi_heap_tests` do what PACOPLAY.DLL does, check
LoadModule's answer and fill the segment.
`win_exec_of_a_loaded_librarys_name_gives_its_instance` checks WinExec's.

## Running it

`build.sh` needs OpenWatcom, and MinGW-w64 for `lmpe.exe` (its compiler in
`MINGW`, else `i686-w64-mingw32-gcc`). `$root` is the checkout, `$box` 86Box's
executable, `$image` a Windows 98 SE image and `$machine` a Windows for
Workgroups 3.11 machine as `fixtures/probe-gdi-blit/README.md` describes.
The paths have to be absolute. For the second command, copy `gdibits.exe`
as `GDIBITS.EXE` next to `run_board.py`, which writes `results/wfw.txt`
there. `gdifull.exe` runs in the same way and writes `C:\GDIFULL.TXT`, and
`loadlib.exe` writes `C:\LOADLIB.TXT`. That one needs `lmdll.dll` as
`C:\LMDLL.DLL` and `lmpe.exe` as `C:\LMPE.EXE`: two more `--put`, or for
the second command two more entries in `run_board.py`'s `puts`.

```sh
rust-dos-lock shared --name gdibits -- python "$root/tools/guest_probe.py" \
  --kind windows --image "$image" --86box "$box" \
  --put "$PWD/gdibits.exe=C:\\GDIBITS.EXE" --run 'C:\GDIBITS.EXE' \
  --log 'C:\GDIBITS.TXT' --done done --work "$PWD/work" \
  --out "$PWD/results-win98se.txt"
RUST_DOS_86BOX=$box PROBE_LOG=GDIBITS.TXT rust-dos-lock shared --name gdibits \
  -- python "$root/fixtures/probe-gdi-blit/run_board.py" wfw "$machine" GDIBITS 0
```
