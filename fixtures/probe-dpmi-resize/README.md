# DPMI's memory blocks for a Win16 program

INT 31h functions 0501h, 0502h and 0503h allocate, free and resize a block
of linear memory. The 32-bit chess engine of Chessmaster 4000 Turbo, a
WATCOM Win386 program, grows its heap with 0503h, which failed every time
in rust-dos. This probe records what a resize gives back, where the block is
afterwards and what it holds.

## The program

`resize.c` is a Win16 program. It marks the first and last byte of each
page of a block, resizes the block and counts the pages that kept their
marks and the new ones that hold 0. It writes to `C:\PRB\RESIZE.TXT`.
`build.sh` builds it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- A block's handle is its address, on a page boundary.
- A resize that needs no more pages than the block has leaves it where it
  is. One made smaller keeps its pages: it grows back to them in place, with
  what they held.
- A resize that needs more pages moves the block. Its address and handle change, it holds what it held, and the old
  handle is gone.
- A size of 0, one far too large, and a handle that isn't one fail, with
  the block as it was. So does 0501h with a size of 0. These calls set CF
  as they fail and leave every register as it was, AX too. The host is of
  DPMI 0.9 (0400h gives 005Ah), which has no error codes.
- New pages hold 0 or what was in them before. rust-dos gives zeros.

rust-dos still answers another call, 0006h for a selector that isn't there,
with the error code 8022h in AX.
