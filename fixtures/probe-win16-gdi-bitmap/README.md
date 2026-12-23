# Bitmaps in GDI's data segment, and LoadModule of a loaded library

What a Windows 3.1 program finds when it looks for a bitmap's bits in
GDI's own memory. The player of Hell Cab's animations (1993,
PACOPLAY.DLL) draws into them there. It gets the handle of GDI's data
segment by calling LoadModule for "GDI" with a parameter block, and goes
on from the bitmap's handle, an offset in that segment, to the bitmap's
object, its device BITMAP and bmBits.

`gdibits.c` calls LoadModule for system modules that are loaded and
SystemHeapInfo, then follows that way for six bitmaps, before SelectObject,
with the bitmap selected and after it, and draws into them with GDI and
through bmBits. The logs are from Windows for Workgroups 3.11
(`results-wfw311.txt`) and Windows 98 SE (`results-win98se.txt`), both in
86Box on a desktop of 256 colours. On Windows 98 SE a 32-bit program,
`gdi32.c`, starts it with five bitmaps of its own.

- **LoadModule** gives, on both, a handle of the library's data segment
  for GDI, USER, KERNEL and MMSYSTEM, by the module's name and for GDI by
  its file's name too. The module's usage grows by 1 (MMSYSTEM's by 2 on
  Windows 98 SE). A name that isn't there gives 2.
- **SystemHeapInfo** of TOOLHELP gives the same two segments, GDI's and
  USER's, on both.
- **Both systems** have the way to the bits in GDI's segment, with the same
  steps: the word at the bitmap's handle is the object's offset, the object
  has "KO" at +2 and the handle of its global block at +0Ah, and the block
  starts with the device BITMAP, whose bmBits is at +0Ah. bmBits is NULL
  until the bitmap is first selected into a DC, and stays when it is
  deselected.
- **A 32-bit program's bitmap** has its entry and object in the segment too,
  on Windows 98 SE, and no block: the handle at +0Ah is 0. That was
  measured for a monochrome and a colour one of 24 by 3, before and after the
  program drew into them, and not for larger ones or while one is selected.
- **A DIB section** has no block on Windows 98 SE either, a 16-bit program's
  or a 32-bit one's. Windows for Workgroups 3.11 has no CreateDIBSection.
- **SelectObject** also changes fields nobody is known to read: the object's
  words at +0Ch and +0Eh and the block's at +14h on Windows for Workgroups
  3.11, and the object's at +10h and +12h and the block's at +14h on Windows
  98 SE.
- **Windows for Workgroups 3.11:** GDI's drawing shows in the bits at
  once, and what is written to them shows in GetPixel and GetBitmapBits.
  A bitmap over 64 KB has only whole lines in each 64 KB: 640 by 480 has 102
  (the word at +18h) and 256 bytes after them that nothing uses (+1Ah). On
  Windows 98 SE its lines go on across 64 KB.
- **Windows 98 SE:** that holds for the monochrome bitmap and the colour
  bitmaps of 2 by 2 and 8 by 8. The lines of a colour bitmap are a multiple
  of 8 bytes apart there, which the word at +0Eh gives, more than
  bmWidthBytes for the narrow ones. GDI's drawing into the bitmaps of 13 by
  5 and 512 by 384 doesn't show in their bits, nor the bits in GetPixel, with
  this machine's S3 driver. Why is a guess: the driver may keep those in
  video memory. Hell Cab's films show on the same machine
  (`fixtures/hell-cab/README.md`).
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
the first DOS box opens, for WinExec of a .COM file. What follows in the log
is from Windows 98 SE alone. Up to there both systems do the same:

- All three look for a loaded library by the base name alone, whatever the
  folder and the extension are. `C:\LM\N\LMDLL.EXE`, another 16-bit program,
  gives LMDLL's instance and starts nothing. So do USER.EXE by its path, a
  Win32 program (`lmpe.c`), a DOS program in an .EXE file and a file that
  isn't there.
- That name is the module's. LMFILE.DLL, whose module is LMMOD, is found as
  LMMOD with any extension or none, and as LMFILE.DLL, its file's name, in
  any folder. LMFILE and LMFILE.EXE give 2.
- WinExec of a .COM file starts it in a DOS box all the same, on both, and
  on Windows 98 SE so do WinExec and AH=4Bh of a .COM, .BAT or .PIF file.
  LoadModule gives the library's instance for those too, on both for the
  .COM file.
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

So rust-dos gives every 16-bit program a loaded library's instance from the
three calls, and GDI's is a segment with every program's bitmaps
(`src/win32/shims/win31/gdi_heap.rs`), a 32-bit program's and a DIB section
without a block, as on Windows 98 SE. Where the two systems differ, it
follows Windows for Workgroups 3.11, on its built-in Windows 98 SE too: the
lines are bmWidthBytes apart, with the gap in each 64 KB of a larger bitmap,
and all of GDI's drawing shows in the bits. What it does unlike both:

- bmBits is there before the bitmap is first selected too, and SelectObject
  leaves the other fields alone.
- A bitmap that the segment has no room for is made all the same, and isn't
  in it.
- The bitmaps are there once a program calls LoadModule or SystemHeapInfo,
  or gets the segment's selector from GlobalLock, GlobalWire, GlobalFix,
  LockSegment, GlobalHandle or GlobalHandleToSel. One that uses
  LoadLibrary's instance as a selector without any of them, or finds the
  segment with TOOLHELP's other calls, sees it empty.
- USER's segment has the right size and nothing in it.
- WinExec and AH=4Bh of a .COM, .BAT or .PIF file that isn't there give 2,
  where Windows 98 SE opens a DOS box for it (WINOA386.MOD).
- LoadModule of a DOS program with a name of its own starts it (#5098).
- A bitmap with a row of 64 KB or more (at 32 bits, from 16,384 pixels on)
  has no block, as its device BITMAP couldn't say how long a row is. The
  probe has none.
- Windows 98 SE's CreateDIBSection is missing in 16-bit programs (#4750).
- GlobalWire of the instance gives the selector, as on Windows for
  Workgroups 3.11, and not 0 as on Windows 98 SE. Other words of an object,
  such as the ones at +14h and +1Ah on Windows 98 SE, are 0.
- MMSYSTEM's usage grows by 1, not by 2 as on Windows 98 SE.

LoadModule with a parameter block of a library that isn't loaded yet
wasn't measured (#1987).

The tests in `win16_gdi_heap_tests` do what PACOPLAY.DLL does, check
LoadModule's and SystemHeapInfo's answers and fill the segment.
`win_exec_of_a_loaded_librarys_name_gives_its_instance` checks WinExec's.

## Running it

`build.sh` needs OpenWatcom, and MinGW-w64 for `lmpe.exe` and `gdi32.exe`
(its compiler in `MINGW`, else `i686-w64-mingw32-gcc`). `$root` is the
checkout, `$box` 86Box's executable, `$image` a Windows 98 SE image and
`$machine` a Windows for Workgroups 3.11 machine as
`fixtures/probe-gdi-blit/README.md` describes. The paths have to be
absolute. For the second command, copy `gdibits.exe` as `GDIBITS.EXE` next
to `run_board.py`, which writes `results/wfw.txt` there. For a 32-bit
program's bitmaps, put `gdi32.exe` as `C:\GDI32B.EXE` too and run that one.
`gdifull.exe` runs in the same way and writes `C:\GDIFULL.TXT`, and
`loadlib.exe` writes `C:\LOADLIB.TXT`. That one needs `lmdll.dll`,
`lmfile.dll` and `lmpe.exe` in `C:\`: more `--put`s, or for the second
command more entries in `run_board.py`'s `puts`.

```sh
rust-dos-lock shared --name gdibits -- python "$root/tools/guest_probe.py" \
  --kind windows --image "$image" --86box "$box" \
  --put "$PWD/gdibits.exe=C:\\GDIBITS.EXE" --run 'C:\GDIBITS.EXE' \
  --log 'C:\GDIBITS.TXT' --done done --work "$PWD/work" \
  --out "$PWD/results-win98se.txt"
RUST_DOS_86BOX=$box PROBE_LOG=GDIBITS.TXT rust-dos-lock shared --name gdibits \
  -- python "$root/fixtures/probe-gdi-blit/run_board.py" wfw "$machine" GDIBITS 0
```
