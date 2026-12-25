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
UnlockSegment give. Then come three locks and four unlocks with each pair,
GlobalPageLock and GlobalPageUnlock included, and the cases that the last
lines name: 300 page locks and as many unlocks, each call at a count of
255, the calls with the block's selector, with what is no block and with
the program's own data segment, and what a discard does with page locks.

`build.sh` builds it with Open Watcom.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and the fix: `results-rust-dos-main.txt` and
  `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- GlobalUnWire gives 0 while the block is still locked and FFFFh once it
  isn't, also when it wasn't locked before. It gives 0 for a freed block.
- GlobalUnlock gives the locks left of a discardable block, else 0.
- GlobalWire and GlobalFix count up, GlobalUnWire and GlobalUnfix down, for
  fixed, moveable and discardable blocks.
- GlobalLock and GlobalUnlock count only for a discardable block. For the
  others GlobalLock gives the pointer, GlobalUnlock gives 0, and the count
  stays as it was, whatever GlobalWire or GlobalFix made it. The program's
  data segment is one of the others.
- LockSegment and UnlockSegment count as GlobalLock and GlobalUnlock do,
  only for a discardable block. Both give the block's handle, for its
  selector and for -1 (DS). They give 0 for a freed block and for a selector
  that doesn't start one: an alias, or the second 64 KB's.
- GlobalPageLock adds to the count too, and GlobalPageUnlock takes it back.
  They take the block's handle or its first selector, and give the page
  locks there are after the call, or 0 for anything else. Without a page
  lock GlobalPageUnlock does nothing. A block has at most 255 page locks:
  one more GlobalPageLock gives 0 and adds nothing.
- GlobalUnWire takes a page lock from the count as any other. The
  GlobalPageUnlock after it then takes the count from 0 to 255.
- At a count of 255 GlobalWire and GlobalPageLock go on to 0, as GlobalLock
  does for a discardable block, and a GlobalPageUnlock that has a page lock
  to take goes to 254. The others leave it, and GlobalUnWire and
  GlobalUnlock say that no lock is left (FFFFh and 0).
- GlobalFix and GlobalUnfix leave the block's handle in AX.
- A discarded block counts no locks. GlobalWire gives its handle for the
  selector, GlobalUnWire, LockSegment and UnlockSegment the handle, and
  GlobalLock, GlobalUnlock and GlobalPageLock 0.
- GlobalDiscard goes by the count: it doesn't discard a block with only a
  page lock, and does once GlobalUnWire took that lock from the count. One
  GlobalWire, GlobalLock, GlobalFix or LockSegment keeps it from it, and so
  does a count of 255. The discard ends the page locks: a block that had
  two and is made anew by GlobalReAlloc has none.
- GlobalWire, GlobalUnWire, GlobalFix, GlobalUnfix, GlobalLock and
  GlobalUnlock take the block's selector as well as its handle. All ten
  functions give 0 for 0, a freed block and what never was one.
- The program's data segment counts GlobalWire, GlobalFix and
  GlobalPageLock as any other block.
- TOOLHELP's wcLock is the count, page locks included, and wcPageLock the
  page locks.

## What rust-dos does differently

- The handle of a fixed block is its selector on rust-dos, and one less on
  Windows. A program gets the handle from the call and passes it back, and
  both numbers work with every function here.
- GlobalFlags of the program's data segment has the bit 0400h on Windows,
  which the GMEM_ flags of `windows.h` don't name. rust-dos gives only the
  named ones.
- TOOLHELP finds a discarded block on rust-dos, with 0 for both locks. On
  Windows GlobalEntryHandle fails for it.
