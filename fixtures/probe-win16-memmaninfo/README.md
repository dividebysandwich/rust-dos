# What Windows 98 tells a Win16 program about its memory

This probe is for the memory figures that the built-in Windows gives a
16-bit program: TOOLHELP's MemManInfo, KERNEL's GetFreeSpace and
GlobalCompact, and the DPMI calls 0500h (free memory information) and
0604h (page size). Macromedia Director 5's 16-bit projector, which
GeoSafari History (1997) runs as GEOHIST.EXE, adds MemManInfo's pages
to GetFreeSpace to size the memory it keeps its casts in.

## The program

`mem.c`, a Win16 program, writes GetWinFlags and GetVersion, then a
report three times: at its start, after it has allocated and locked
4 MB with GlobalAlloc, and after it has freed them. Each report has
MemManInfo's fields, GetFreeSpace(0), GlobalCompact(0), the first 12
dwords that DPMI 0500h writes and what 0604h returns. Last, it asks
GlobalAlloc for moveable blocks of GlobalCompact(0)'s size and of sizes
about it, and GlobalReAlloc to grow a block of 16 bytes to some of
them, and writes whether each gave a block and its GlobalSize. It
writes to `C:\PRB\MEM.TXT` and a last line `done`.

It was built with Open Watcom C 2.0 beta (December 2026):

    wcl -bt=windows -l=windows -zW mem.c toolhelp.lib

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, on the standard machine of
  `tools/guest_probe.py`, started from WIN.INI's `run=` line by the
  script, with 64 MB (`results-win98se-86box-64mb.txt`) and with 128 MB
  (`results-win98se-86box-128mb.txt`). The run with 64 MB was made
  before the probe had its GlobalAlloc and GlobalReAlloc lines.
- **rust-dos**, pull request #3778 (which this change is stacked on),
  through the same script on its built-in Windows 98 SE with 64 MB:
  `results-rust-dos-pr3778.txt`.
- **rust-dos** with this change, the same way:
  `results-rust-dos-branch.txt`.

## What it found

On Windows 98 SE with 64 MB, at the start:

| Figure | Value | What it is |
|---|---|---|
| TotalPages | 16247 | the RAM Windows manages, in 4 KB pages |
| FreePages | 10760 | RAM pages not in use |
| MaxPagesLockable | 12807 | about the free and the discardable pages |
| TotalUnlockedPages | 12855 | about the same |
| SwapFilePages | 16247 | the swap file, as large as the RAM |
| MaxPagesAvailable, FreeLinearSpace | 32494 | RAM and swap file together |
| LargestFreeBlock | 32494 pages in bytes | the same in bytes |
| TotalLinearSpace | 477519 | 461272 plus TotalPages |
| GetFreeSpace(0) | 66547712 | TotalPages times 4096 |
| GlobalCompact(0) | 0xFF0000 | the largest block GlobalAlloc gives |

DPMI 0500h writes MemManInfo's nine figures in its first nine dwords,
with 461272 in the ninth (the swap file's pages there), and -1 in the
rest. DPMI 0604h gives BX 0 and CX 4096. With 128 MB the figures grow
with the RAM (TotalPages 32631, GetFreeSpace 133656576). Taking 4 MB
lowers FreePages, MaxPagesLockable and TotalUnlockedPages by 3 pages
only, since Windows hands out the pages as they are touched; the other
figures stay.

rust-dos before this change gave a FreePages, FreeLinearSpace and
SwapFilePages of 0, a TotalLinearSpace of 4096 and a GetFreeSpace of
16 MB, whatever the memory. With this change it takes the figures from
its own memory in the same way: the free RAM pages, the page file (as
large as twice the RAM), the RAM and page file together as the
available space, GetFreeSpace as the smaller of that and the RAM, and
GlobalCompact as the available space up to 0xFF0000. GlobalCompact,
DPMI 0604h and the last three dwords of DPMI 0500h match Windows 98,
and GetFreeSpace is TotalPages in bytes on both. The others differ,
with 64 MB:

| Figure | Windows 98 SE | rust-dos | Why |
|---|---|---|---|
| SwapFilePages | 16247 | 32768 | the page file is twice the RAM |
| MaxPagesAvailable, FreeLinearSpace | 32494 | 48488 | the free RAM and the page file's room |
| LargestFreeBlock | 133095424 | 198606848 | the same in bytes |
| TotalLinearSpace | 477519 | 49152 | the page file and the RAM |
| DPMI 0500h's ninth dword | 461272 | 32768 | the page file's size |
| FreePages, MaxPagesLockable | 10760, 12807 | 15750, 15750 | all of the pool's free memory; Windows keeps some for itself |
| TotalUnlockedPages | 12855 | 15754 | the free pages and the pageable ones |
| TotalPages | 16247 | 16384 | all of the RAM |

Windows gives as available twice its RAM, where rust-dos gives about
three times as much, as its page file is larger.

GlobalAlloc on Windows 98 SE gives a block of 0xFF0000 bytes, what
GlobalCompact(0) reports, and of any size down to 0xFEFFE0, with a
GlobalSize of 0xFF0000; one byte more fails. GlobalReAlloc of a block
of 16 bytes to 0xFEFFE1, 0xFF0000 or 0xFF0001 fails. rust-dos before
this change refused GlobalAlloc above 0xFEFFE0, so a block of the size
GlobalCompact reported failed. With this change GlobalAlloc gives up to
0xFF0000, and GlobalReAlloc fails for the three as before. One figure
still differs: a block of 0xFEFFE0 has that GlobalSize here, where
Windows rounds it up to 0xFF0000 (#3787).

Since #1065 the page file is 1 GB whatever the RAM is, and rust-dos
reports to Win16 programs what Windows 98 SE does here: a SwapFilePages
as large as TotalPages, and both together as MaxPagesAvailable,
FreeLinearSpace and LargestFreeBlock. DPMI 0500h's ninth dword is the
page file's full size, which TotalLinearSpace adds to TotalPages, as on
Windows. It is 262144 pages here and 461272 there, where the disk had
more than 1 GB free.
