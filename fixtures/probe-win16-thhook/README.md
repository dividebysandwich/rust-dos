# KERNEL's THHOOK and the selector table

This probe is for KERNEL's exported variable THHOOK (ordinal 332),
which Macromedia Director 5's 16-bit projector reads to count the
global heap's blocks. GeoSafari History (1997) runs such a projector,
`GEOHIST.EXE`. When KERNEL has no THHOOK, the projector's count starts
at 0, drops below 0 to 65535 as it frees blocks it took earlier, and
from then on the projector refuses every block of 8 KB or more unless
it can purge cast members for it: the game stops with "Not enough
memory to load "Game5"" when a game starts (#3741).

## The program

`thhook.c`, a Win16 program, finds THHOOK with GetProcAddress and
writes its first 14 words, the global heap's handle and selector
(the first two words) and the selector table's length and place
(SelTableLen at 16h, SelTableStart at 18h). It then reaches the table
the way the projector does, with a selector of its own whose base is
the heap's base plus SelTableStart, and counts the table's dwords that
aren't 0: at its start, after it has taken 100 moveable blocks of
16 KB, and after it has freed them. It also writes the entries of its
own data segment and of the first block, and the 16 bytes each points
to in the heap's segment. Last, it takes a selector from AllocSelector
with its data segment to copy, one from AllocSelector(0) and one from
DPMI function 0000h, and writes their entries, the count with them and
the count once it has freed them. It writes to `C:\PRB\THHOOK.TXT` and
a last line `done`.

It was built with Open Watcom C 2.0 beta (December 2026):

    wcl -bt=windows -l=windows -zW thhook.c

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, on the standard machine of
  `tools/guest_probe.py`, started from WIN.INI's `run=` line by the
  script: `results-win98se-86box.txt`.
- **rust-dos**, pull request #3778 (which this change is stacked on),
  through the same script on its built-in Windows 98 SE:
  `results-rust-dos-pr3778.txt`.
- **rust-dos** with this change, the same way:
  `results-rust-dos-branch.txt`.

## What it found

On Windows 98 SE, THHOOK's first two words are both 00F7h, the global
heap's handle and selector. SelTableLen is 8000h, four bytes for each
of the LDT's 8192 entries, and SelTableStart is 1FDE40h in the heap's
segment. 534 of the entries are used at the start. The 100 blocks add
100, one each, and freeing them takes the count back to 534. A used
entry is the offset of the selector's arena in the heap's segment, 32
bytes apart from one block to the next; the arena has the block's
linear address at its eighth byte and its size after that. The
selectors from AllocSelector and DPMI function 0000h have entries of 0,
and leave the count at 534: the table counts the global heap's blocks,
not every selector in use.

rust-dos before this change has no THHOOK: GetProcAddress returns 0.

With this change, KERNEL has THHOOK in its data segment. Its first two
words are the handle and selector of a block that holds the table at
offset 20h, and SelTableLen is 8000h. An entry isn't 0 while a global
block starts at its selector, from the block's allocation to its free,
and the other selectors, AllocSelector's and DPMI's among them, have 0,
as on Windows 98 SE. The used entries all point to one arena of zeros
after the table, since the built-in Windows keeps its arenas
elsewhere, and THHOOK's other fields (the modules' and the tasks') are
0 (#3786). The count moves by one for each block and not for the other
selectors, as on Windows 98 SE; it starts lower, as the built-in
Windows has fewer blocks.
