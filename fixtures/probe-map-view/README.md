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

`results-rust-dos-branch.txt` is the same probe on the branch's build.

## The second probe

`mapv2.c` settles what the first left open. It walks the shared arena
(80000000 to BFFFFFFF) with VirtualQuery before it maps anything, then
logs the cases its comment lists: the page before the first small view
and FlushViewOfFile and VirtualAlloc(MEM_COMMIT, PAGE_READONLY) on it;
views made while a lower and a higher hole are free; a mapping made
and not viewed while another is made and viewed; a view unmapped with
its handle still open; small views right after a read-only, a
copy-on-write and an uncommitted SEC_RESERVE view; a second process
that looks at the first one's view and maps one of its own; and the
page before the first view once every view is gone. It is built as
`mapv.c` is, and run the same way with `MAPV2.EXE` and
`C:\MAPV\MAPV2.TXT`. `results2-win98se-86box.txt` is Windows 98 SE's
log, `results2-rust-dos-main.txt` main's and
`results2-rust-dos-branch.txt` the branch's.

What Windows 98 SE does:

- **The page before the first small view comes with the first
  mapping and stays.** 825DA000 is free in the walk before any mapping,
  and is a committed read/write page once the first view is at
  825DB000. It is still there, readable, after every view and handle of
  the probe is gone. FlushViewOfFile on it returns FALSE and leaves the
  last error as it was. VirtualAlloc(MEM_COMMIT, PAGE_READONLY) on it
  returns its address and leaves it read/write.
- **A view goes in the lowest free place that fits.** With the first
  of three one-page views (825DC000) and the third let go, the next
  one-page view goes to 825DC000. The third had gone to 82858000,
  because 825DE000 on is the system's (the walk), and so does a later
  0x20000-byte view. What lies before a view is whatever is there: the
  pages before 82858000 are the system's reservation, which is why the
  first probe's large views had reserved pages before them.
- **A mapping takes its place when it is first mapped, and keeps it
  while its handle is open.** Mapping A made and not viewed, then B
  made and viewed, puts B at 825DC000 and A at 825DD000. A view C
  unmapped with its handle still open keeps its page, committed and
  readable: the next mapping goes after it, and C mapped again is at
  its old address.
- **What lies before a small view keeps its protection.** After a
  read-only view it can be read and not written; after a copy-on-write
  view it can be read and written; after an uncommitted SEC_RESERVE
  view it can't be read.
- **Every process sees every mapping.** A second process that has
  mapped nothing of the first one's reads the first one's view, at the
  same address, committed and read/write.

The branch does the first, second and fourth as Windows 98 SE does,
within the built-in Windows' own arena from A0000000. It takes a
mapping's place when the mapping is made (#4495), and a process sees
only the mappings it has a view of (#4489).
