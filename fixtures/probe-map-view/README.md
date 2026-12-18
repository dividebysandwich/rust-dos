# Where Windows 98 SE puts a view of a file mapping

This probe was for Fur Fighters, whose setup installs Windows Installer
1.2 (`INSTMSIA.EXE`). MSI.DLL adds lines to WININIT.INI through a view
of a mapping of the file, made for the file's size plus the new text,
and first compares the two bytes before the end of the old text with
"\r\n". With no WININIT.INI yet the file is new and empty, so it reads
the two bytes before the view. On the built-in Windows that read
faulted (#4481).

`mapv.c` makes the same calls: CreateFileA with OPEN_ALWAYS on a new
file (read and write, no sharing, FILE_FLAG_SEQUENTIAL_SCAN),
CreateFileMappingA with PAGE_READWRITE for the file's size plus 0x4A
bytes, and MapViewOfFile with FILE_MAP_WRITE. It does this for three
empty files (the first unmapped before the second, the second left
mapped), a file with 24 bytes of text, an empty file mapped for
0x12345 more bytes, and page file mappings of 0x1000 and 0x20000
bytes. For each view it logs its address, VirtualQuery's
MEMORY_BASIC_INFORMATION for the view, for the byte before it and for
the page 64 KB before it, IsBadReadPtr and IsBadWritePtr of the two
bytes before it, and those bytes when they can be read. It writes
`C:\MAPV\MAPV.TXT` and shuts Windows down.

Build it with MinGW (WSL's was used):

```sh
i686-w64-mingw32-gcc -march=i386 -Wall -Wextra -Werror -Os -nostdlib \
    -Wl,--entry,_entry -Wl,--subsystem,windows mapv.c -o MAPV.EXE \
    -lkernel32 -luser32
```

## The runs

`results-win98se-86box.txt` is Windows 98 SE's log (GetVersion
C0000A04), in 86Box on `tools/guest_probe.py`'s standard machine,
started with

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'MAPV.EXE=C:\MAPV\MAPV.EXE' --run 'C:\MAPV\MAPV.EXE' \
    --log 'C:\MAPV\MAPV.TXT' --done done \
    --out fixtures/probe-map-view/results-win98se-86box.txt \
    --rust-dos RUST_DOS --windows-version 98se \
    --rust-dos-out fixtures/probe-map-view/results-rust-dos-main.txt
```

`results-rust-dos-main.txt` is the built-in Windows of main
(5a8e47949) in the same run.

## Results

- **Views are placed a page apart.** The small views (a page each) are
  at 825DB000, 825DC000 and 825DD000: the first file's place is used
  again after it is unmapped, and the third view goes on the page after
  the second while the second is still mapped. The larger views are at
  82858000, which isn't a 64 KB boundary.
- **The page before a small view is committed.** VirtualQuery of the
  byte before each small view gives a one-page allocation of its own,
  committed (state 1000), PAGE_READWRITE (4), allocated with
  PAGE_NOACCESS (1), MEM_PRIVATE: what it gives for a view. The two
  bytes before the view can be read and written (IsBadReadPtr and
  IsBadWritePtr return 0), and are 00 00.
- **Before a large view, the pages are only reserved** (state 2000) in
  an allocation at 82828000, and IsBadReadPtr returns 1.
- Views of files and of the page file are placed alike.

On main the views are 64 KB apart from A0000000, the bottom of the
mappings' part of the arena, and the pages before them are free:
IsBadReadPtr returns 1 for every view.

What the page before Windows 98 SE's first small view holds isn't
known: its shared arena has the system's memory and every process's
mappings in it, and the probe doesn't identify them.
