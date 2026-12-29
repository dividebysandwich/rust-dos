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
and draws a CopyCursor of it.

`curcall.c` gives the handle to the other global memory calls, and writes
the hot spot, both masks after the unlock, the width and the height. It
reads the hot spot back with GetIconInfo and draws a CopyIcon, and loads the
written cursor from the resources again. Last it calls the ones that change
or free a block.

`curshow.c` writes into the memory of the mouse's pointer, to see when the
screen shows it. The digit at the end of its name is the case, so copy it to
`CURSHOW1.EXE` and so on.

`build.sh` builds them with Open Watcom. Run `CURBITS.EXE`, which writes
`C:\PRB\CURBITS.TXT`, `CURCALL.EXE`, which writes `C:\PRB\CURCALL.TXT`, and
each `CURSHOW` with `--shot`, for a picture.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`,
  `results-win98se-86box-curcall.txt` and
  `results-win98se-86box-curshow.txt`.
- **rust-dos**: `results-rust-dos-main.txt` before the change, and
  `results-rust-dos-branch.txt` and `results-rust-dos-branch-curcall.txt`
  with it.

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
- The pointer on the screen shows it once ShowCursor shows the pointer again
  or SetCursor sets it after another one. Neither GlobalUnlock, SetCursor of
  the same handle nor a move does it. EcoQuest 2 writes between
  ShowCursor(FALSE) and ShowCursor(TRUE).
- GlobalWire gives the same pointer too, and counts, as GlobalFix does.
  GlobalUnWire and GlobalUnfix take it back. GlobalUnlock gives 0.
  GlobalHandle gives the handle and the selector for either.
- GlobalReAlloc gives the same handle, with the picture.
- GlobalFree gives 0 and the cursor is gone (GlobalSize gives 0 and it draws
  nothing), also with the selector, for one from LoadCursor and for one of
  the system's. For the system's cross the size alone shows it: the row that
  the probe draws is empty before too. LoadCursor gives no working cursor for
  these after that. Whether it gives the old handle or none isn't logged.
- FreeResource gives 0. A cursor from CreateCursor is gone, and one from
  LoadCursor stays.
- The masks can be written after the unlock.
- A width or a height written there stays in the header, through an unlock
  and a lock too, and DrawIcon then draws nothing of the picture where the
  probe looks.

## What rust-dos does differently

- IDI_HAND and IDC_CROSS are rust-dos's own, and an icon's image is in the
  desktop's format, which was 32 bits in the run and 8 on Windows.
- The handle isn't the selector with bit 0 clear.
- LoadCursor of a cursor that GlobalFree destroyed loads it anew.
- A width or a height written there stays in the header as on Windows, but
  the picture is drawn in the size it was made with.
- USER has no GetIconInfo (USER.395) for 16-bit programs, so that part of
  the log is missing. The test `a_cursor_has_the_bits_written_into_its_memory`
  checks the hot spot.
