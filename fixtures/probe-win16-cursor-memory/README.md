# The memory of a 16-bit program's cursors and icons

EcoQuest 2 and The Dagger of Amon Ra (Sierra's SCI interpreter for
Windows) load one cursor and write each of their pointers into it, through
LockResource of the cursor's handle. On rust-dos that gave no memory, and
the pointer stayed the loaded one, two thin lines. What is in that memory,
and when does a change show?

`curbits.c` locks a cursor from CreateCursor, one from its resources, an
icon from CreateIcon, IDC_ARROW and IDI_HAND, and writes the handle's flags
and size, the first 12 bytes, and the first two rows of both masks. "drawn"
is what DrawIcon shows of each row on black and on white. For the program's
own it then writes into the memory, and draws before and after the unlock,
and draws a CopyCursor of it. `build.sh` builds it with Open Watcom. Run
`CURBITS.EXE`, which writes `C:\PRB\CURBITS.TXT`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**: `results-rust-dos-main.txt` before the change and
  `results-rust-dos-branch.txt` with it.

## What Windows 98 SE does

- The handle is a global block's: LockResource and GlobalLock give the same
  pointer.
- The block holds the hot spot's x and y, the width, the height and the
  bytes a row of the AND mask, a word each, then a byte each for the planes
  and the bits a pixel. The AND mask follows, then the XOR mask or the
  color image in the display's format. An icon's hot spot is its middle.
- What is written there shows in the next DrawIcon, locked or not, and is in
  a copy. The hot spot can be written too.
- LoadCursor of the same resource gives the same handle, with the changes.

## What rust-dos does differently

- IDI_HAND is rust-dos's own picture, and an icon's image is in the
  desktop's format, which was 32 bits in the run and 8 on Windows.
