# Which shrinks from a DIB section merge pixels

3-D Ultra Pinball draws its table in an 8-bit DIB section and shrinks it
into its window with StretchBlt, in the default stretch mode BLACKONWHITE.
rust-dos merged the pixels left out into those kept, as Windows does for
some formats, and at 8 bits that ANDs palette indices: the table had
streaks of other colors. Which shrinks merge?

`shrink.c` shrinks 4 by 2 pixels to 2 by 1 from DIB sections of 1, 4, 8, 16
(5:5:5 and 5:6:5), 24 and 32 bits, from a bitmap of the screen's format and,
with StretchDIBits, from the sections' pixels, into a window, such a bitmap
and sections of 8 to 32 bits, on desktops of 8, 16, 24 and 32 bits. Each
line of `C:\PRB\SHRINK.TXT` gives the source pixels, 0 to 7, that each of
the two target pixels depends on: in COLORONCOLOR, then in BLACKONWHITE
with SRCCOPY, SRCAND, NOTSRCCOPY, and SRCCOPY with the target running back.
"5 7" merges nothing, "0145 2367" merges all.

`build.cmd` builds it with the Visual Studio 2019 Build Tools. Run
`shrink.exe`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, whose S3 ViRGE has desktops of 8, 16 (5:5:5) and
  24 bits: `results-win98se-86box.txt`, from the probe before it had
  StretchDIBits.
- The same with an S3 Trio64 (`--set Video.gfxcard=s3_trio64_pci`), once
  its driver was installed, with desktops of 8, 16 (5:6:5) and 32 bits:
  `results-trio64-win98se-86box.txt`.
- **rust-dos**, with the Trio64's desktops: `results-rust-dos-main.txt`
  before the change and `results-rust-dos-branch.txt` with it.

## What Windows 98 SE does

In BLACKONWHITE:

- Between a DIB or a section and a target of the same format of 8, 16 or 32
  bits nothing merges: "8 to window" on the 8-bit desktop, "16 565 to
  window" on the 5:6:5 one, "16 555 to 16 555". A bitmap of the screen's
  format as the source merges into any section ("bitmap to 8").
- 8-bit pixels don't merge on a 16-bit desktop either, into a window or a
  bitmap, nor, on any desktop, with StretchDIBits into a 16-bit section
  ("StretchDIBits 8 to 16 555"). From an 8-bit section into a 16-bit one
  they do ("8 to 16 555").
- A bitmap of the screen's format doesn't merge into a window or another
  such bitmap, but on the 24-bit desktop ("bitmap to window").
- Everything else merges: other changes of format, and 1, 4 and 24 bits.
- Through another ROP than SRCCOPY only 8 bits to 8 bits don't merge.
- With the target running back every shrink merges.

StretchDIBits on a 24-bit desktop, WHITEONBLACK, RLE DIBs and metafiles'
DIB records weren't probed here. rust-dos draws them by the same rules.

## What rust-dos does

The branch gives every line of the Trio64's results. The ViRGE's 24-bit
desktop wasn't run in rust-dos.
