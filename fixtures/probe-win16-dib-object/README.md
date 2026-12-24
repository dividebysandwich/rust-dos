# GetObject of a DIB section in a Win16 program

Comet Busters! (#5225) makes a bitmap with WinG, asks GDI's 16-bit
GetObject for its BITMAP and reads the bitmap's rows with GetBitmapBits.
On the built-in Windows it got the start of the 32-bit structure. This
probe records what a Win16 program gets on Windows 98 SE.

## The program

`dibobj.c` makes bitmaps of 37 by 5 with the 16-bit GDI's
CreateDIBSection, or with WinG's WinGCreateBitmap where GDI doesn't have
it, and writes to `C:\PRB\DIBOBJ.TXT` what GetObject returns for several
buffer sizes, how many bytes it writes (the last byte that isn't the 55h
it was filled with) and, for sizes 14 and 200, the words it wrote. BITS
stands for the 16:16 pointer that the bitmap was made with. Then it
calls GetBitmapBits. After that it asks for a plain bitmap, a pen, a
brush, a font and a palette, with and without a buffer, for sections
whose header has a resolution, colour counts or masks, for monochrome,
colour and compatible bitmaps, and for fonts with names of several
lengths. Last, it passes sizes that are negative or run past the end of
the buffer's block, each in a copy of the program started for it, as the
call may end that.

`build.sh` builds it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, on the built-in
  Windows at 256 colours: `results-rust-dos-main.txt` (an earlier version
  of the probe) and `results-rust-dos-branch.txt`. The built-in GDI has no
  16-bit CreateDIBSection (#4750), so the bitmaps are WinG's there, which
  have 8 bits a pixel, and the sections with other headers are missing.

## What Windows 98 SE does

- A DIB section's structure starts with a 16-bit BITMAP of 14 bytes,
  whose bmBits is the pointer that CreateDIBSection gave.
- The BITMAPINFOHEADER follows, with biHeight negative for a top-down
  DIB. The resolution and biClrImportant are the program's. The masks of
  a BI_BITFIELDS section come next, then zeros.
- For a DIB section and for a plain bitmap, a shorter buffer gets the
  first bytes and a longer one is filled with zeros. The size that was
  passed comes back either way. The other objects give the size of
  their structure, and a font's ends with its face name's NUL.
- For a bitmap, a negative size, or one that runs past the end of the
  buffer's block, ends the program.
- bmType is 5250h for a colour bitmap of CreateCompatibleBitmap and 0 for
  the others. rust-dos gives 0 for all (#5268).
- Without a buffer, GetObject returns 0 for every object.
- GetBitmapBits with a count of 0 and no buffer returns 0. With a buffer
  it gives the rows, each a whole number of words, 38 bytes for 37
  pixels of 8 bits.
