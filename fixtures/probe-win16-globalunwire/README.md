# The locks of a global block

EcoQuest 2 (1993) calls GlobalUnWire for each of its blocks until it says
that the block isn't locked any more. On rust-dos it never said so, and the
game stayed black. What do the functions that lock and unlock a global
block give, and which of them count?

## The program

`unwire.c` is a Win16 program. For a fixed, a moveable and a discardable
block it calls GlobalWire, GlobalLock, GlobalFix or LockSegment twice, then
GlobalUnWire, GlobalUnlock, GlobalUnfix or UnlockSegment three times, in
each of the 16 combinations. It writes a line for each to
`C:\PRB\UNWIRE.TXT`: what each call gave (not for the segment functions),
and after the slash what GlobalFlags gave then, whose low byte is the lock
count. The lines after them are a block that is locked with GlobalPageLock
too, one that was freed, one that was discarded, and what LockSegment and
UnlockSegment give.

`build.sh` builds it with Open Watcom.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and the fix: `results-rust-dos-main.txt` and
  `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- GlobalUnWire gives 0 while the block is still locked and FFFFh once it
  isn't, also when it wasn't locked before. It gives 0 for a freed block.
- GlobalUnlock gives 1 while a discardable block is still locked, else 0.
- GlobalWire and GlobalFix count up for every block, GlobalUnWire and
  GlobalUnfix down.
- GlobalLock and GlobalUnlock count only for a discardable block. For the
  others GlobalLock gives the pointer, GlobalUnlock gives 0, and the count
  stays as it was, whatever GlobalWire or GlobalFix made it.
- LockSegment and UnlockSegment count as GlobalLock and GlobalUnlock do,
  only for a discardable block. Both give the block's handle, for its
  selector and for -1 (DS), and 0 for a freed block.
- GlobalPageLock adds to the count too, and GlobalPageUnlock takes it back.
  They give the page locks there are after the call.

## What rust-dos does differently

- GlobalFix and GlobalUnfix have no result. What they leave in AX differs:
  the same number for all blocks on Windows, the block's selector and 0 on
  rust-dos. GlobalUnWire of a discarded block leaves that number too, and
  gives FFFFh on rust-dos.
- The handle of a fixed block is its selector on rust-dos, and one less on
  Windows.
