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

The lines that start with "more" have the shrinks that the log's second line
names: in WHITEONBLACK, with both sides or the source alone running back, up
instead of back, and of other sizes, one of which grows. Their sources are
also the window, an 8-bit section whose color table runs from white to black
("8 other") and the 8-bit pixels as RLE8 codes.

`build.cmd` builds it with the Visual Studio 2019 Build Tools. Run
`shrink.exe`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, whose S3 ViRGE has desktops of 8, 16 (5:5:5) and
  24 bits: `results-win98se-86box.txt`.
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
- With one side running back, or up, every shrink merges.
- With both running back, or up, DIBs and sections go unmerged only into a
  section of their own format: "8 to 8", but not "8 to window" or
  "StretchDIBits 8 to 16 555". A bitmap of the screen's format merges
  where it does running forward ("bitmap to window").
- RLE8 pixels merge only with one side running back, and on the 24-bit
  desktop into a window or a bitmap: they go as pixels of the target's own
  kind.
- WHITEONBLACK merges where BLACKONWHITE does. The other sizes and the other
  color table change nothing either. What doesn't merge shows the pixels
  that COLORONCOLOR shows.

A stretch by one pixel ("5x1 to 4x1", "4x1 to 5x1") from a section to a
section, or between a bitmap of the screen's format and another or a window,
leaves out or repeats the last pixel: it shows 0 1 2 3 and 0 1 2 3 3. A DIB
given to StretchDIBits does so into a section only where its other shrinks
merge ("StretchDIBits 16 555 to 8"). Where they don't, it shows 0 2 3 4 and
0 1 1 2 3, as into a window ("StretchDIBits 8 to 8"). RLE8 pixels leave out
or repeat the last into every target.

Metafiles' DIB records weren't probed here. rust-dos draws them by the same
rules.

## What rust-dos does

The branch gives the Trio64's results, but for one difference that was
there before the change (#5337): "8 other" shows "-" where Windows merges.
WHITENESS and BLACKNESS fill an 8-bit section with the color table's white
and black, and on Windows probably with the indices 255 and 0.

Its 16-bit desktop is 5:6:5, so for the ViRGE's 5:5:5 one "16 555" and "16
565" change places. The 24-bit desktop wasn't run in rust-dos.
