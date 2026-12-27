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
  before the probe had its GlobalAlloc and GlobalReAlloc lines. The runs
  with 16 and 32 MB (`results-win98se-86box-16mb.txt`, `-32mb.txt`) and
  the one beside a program that holds 512 MB (`-64mb-512mb-held.txt`,
  started by `hog.c`) were made for #1065.
- **rust-dos**, pull request #3778 (which this change is stacked on),
  through the same script on its built-in Windows 98 SE with 64 MB:
  `results-rust-dos-pr3778.txt`.
- **rust-dos** with the change this probe was first made for, the same
  way: `results-rust-dos-branch.txt`.
- **rust-dos** with the page file of 1 GB (#1065), with 16, 32, 64 and
  128 MB: `results-rust-dos-1gb-<MB>mb.txt`.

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

With 16 MB the pattern is the same: SwapFilePages is TotalPages (3959),
MaxPagesAvailable twice that, and TotalLinearSpace 461256 more than
TotalPages. GlobalCompact(0) is 16216064 there, what GetFreeSpace gives,
as that is less than 0xFF0000. Another program that holds 512 MB of
committed memory (512 in `hog.c`'s `C:\PRB\ARG.TXT`) leaves TotalPages,
SwapFilePages, MaxPagesAvailable, GetFreeSpace and GlobalCompact as they
were on a machine with 64 MB.

The built-in Windows computes the figures the same way from its own
memory. With 64 MB:

| Figure | Windows 98 SE | rust-dos | Why |
|---|---|---|---|
| TotalPages, SwapFilePages | 16247 | 16384 | all of the RAM |
| MaxPagesAvailable, FreeLinearSpace | 32494 | 32768 | twice that |
| LargestFreeBlock | 133095424 | 134217728 | the same in bytes |
| DPMI 0500h's ninth dword | 461272 | 262144 | the page file's full size, which is 1 GB here |
| TotalLinearSpace | 477519 | 278528 | that and TotalPages |
| FreePages, MaxPagesLockable | 10760, 12807 | 15749, 15749 | Windows uses more memory itself |
| TotalUnlockedPages | 12855 | 15753 | the free pages and the pageable ones |
| GetFreeSpace(0) | 66547712 | 67108864 | TotalPages in bytes |

GlobalCompact(0), DPMI 0604h and the last three dwords of DPMI 0500h are
equal. With 16 MB, GlobalCompact(0) is 0xFF0000 here, as all 16 MB of the
RAM count. Once less can be committed than twice the RAM, the built-in Windows
gives that as available. No probe has Windows that short of memory.

GlobalAlloc on Windows 98 SE gives a block of 0xFF0000 bytes, what
GlobalCompact(0) reports, and of any size down to 0xFEFFE0, with a
GlobalSize of 0xFF0000; one byte more fails. GlobalReAlloc of a block
of 16 bytes to 0xFEFFE1, 0xFF0000 or 0xFF0001 fails. rust-dos before
this change refused GlobalAlloc above 0xFEFFE0, so a block of the size
GlobalCompact reported failed. With this change GlobalAlloc gives up to
0xFF0000, and GlobalReAlloc fails for the three as before. One figure
still differs: a block of 0xFEFFE0 has that GlobalSize here, where
Windows rounds it up to 0xFF0000 (#3787).
