# The bars in QuickTime 2.1.1's Apple Video films

Over the Reich's opening films had black bars 4 pixels high on the
built-in Windows. QuickTime's decoder for them, RPZA32.QTC, moves its
pointer on with `lea di,[edi+eax*8]` in six of its loops for 565 desktops,
so a row that crosses a multiple of 64 KB goes on 64 KB too low. Does
Windows 98 SE show the bars too, or does it put the film's memory where no
row crosses one?

## The programs

- `gablock.c` allocates blocks of 4 KB to 2 MB with GlobalAlloc, movable
  and fixed, and then the 26408h bytes that QuickTime takes for a film of
  320x240 in 16-bit color, after more and more small blocks. For each it
  writes the address, its offset in 64 KB (`off`) and what VirtualQuery
  says.
- `qtfilm.c` sets the desktop to 800x600 in 16-bit color, asks DCIMAN32.DLL
  for a DCI provider and its primary surface, and starts QuickTime's own
  Movie Player (PLAY32.EXE) with `C:\PRB\FILM.MOV`. While the film plays,
  it takes pictures of the screen, lists the player's large heap blocks
  with Toolhelp and its large regions, and writes a copy of the film's
  block to a file. It ends its log with QuickTime's settings. The player
  runs as its debuggee: with `PAD=N build.sh` it gets a block of N bytes
  of its heap before its own code runs, which moves the film's block.
- `rows.py` reads the copies of the film's block and counts, for each row
  of blocks, the columns in which its first row differs from the row above
  it. A bar's two edges stand out there.

`build.sh` builds the first two with MinGW. QTFILM needs QuickTime 2.1.1 (the
32-bit one, with RPZA32.QTC 2.1.1.57) and an Apple Video film of 320x240.
Neither is in the repository. The runs used the first film of Over the
Reich's CD, `OTR/VIDEO/0/5.MOV`.

## Where they ran

Windows 98 SE (English) on 86Box 6.0, the standard machine of
`tools/guest_probe.py`, and rust-dos's main (864f244c6):

| Log | System | Card and driver |
|---|---|---|
| `results-gablock-win98se-86box.txt` | Windows 98 SE | S3 ViRGE |
| `results-gablock-rust-dos-main.txt` | rust-dos | |
| `results-qtfilm-win98se-voodoo3-gdi.txt` | Windows 98 SE | Voodoo3 3000, driver 4.11.01.1151, QTW.INI with `Optimize=Driver` under `[Video 32]` |
| `results-qtfilm-win98se-voodoo3-dci.txt` | Windows 98 SE | the same, without that line |
| `results-qtfilm-win98se-virge.txt` | Windows 98 SE | S3 ViRGE |
| `results-qtfilm-win98se-virge-pad2fc.txt`, `-pad590.txt` | Windows 98 SE | S3 ViRGE, with a `PAD` of 2FCh and 590h |
| `results-qtfilm-rust-dos-main.txt` | rust-dos | Voodoo3 |

`Optimize=Driver` is the choice "Video Driver" in QuickTime's control
panel ("Fast - Draw using video card driver"): QuickTime then draws with
GDI and leaves the driver's DCI alone. The logs without
`read` lines are from before `qtfilm.c` copied the block.

## What they show

- **Windows 98 SE puts the film's block at any offset in 64 KB**, as
  rust-dos does: 9094h, F4A4h, 0020h, 642Ch, C840h and so on for the same
  26408h bytes. Neither gives large blocks an alignment.
- **On the Voodoo3 with GDI, Windows 98 SE shows the bars.** The film's
  block is at 004C91B8h. QuickTime keeps 100 rows of 640 bytes in each
  64 KB from its start, so the first row of pixels of the blocks at rows 44
  and 144 crosses a multiple of 64 KB, 36 pixels in. The pictures have bars
  4 pixels high at rows 44 and 144, black or with an older picture of the
  film. On rust-dos the block is at 004EAF30h and the bars at rows 32 and
  132, where that address puts them. What `rows.py` finds in the copies:

  | Copy | Rows whose first row differs most from the one above (columns) |
  |---|---|
  | Windows 98 SE, 1 | 36 (17), **44 (216), 48 (187), 144 (159), 148 (74)**, 164 (12) |
  | Windows 98 SE, 2 | 24 (82), 28 (65), **44 (101), 48 (92), 144 (178), 148 (166)** |
  | Windows 98 SE, 3 | 24 (82), 28 (66), **44 (79), 48 (83), 144 (161), 148 (177)** |
  | Windows 98 SE, 4 | **44 (80), 48 (85)**, 92 (23), **144 (167), 148 (181)**, 160 (32) |
  | rust-dos, 4 | 92 (23), 104 (23), **132 (52), 136 (44)**, 160 (32), 176 (25) |

  Row 32's bar is in a black part of the film in rust-dos's copies. The
  first picture that `qtfilm.c` took there shows it.
- **The first crossing writes outside the film.** 64 KB below row 44 is
  before the film's block: on Windows 98 SE at 004C0000h, inside the
  player's block at 004891B0h, on rust-dos at 004E0000h, inside the one at
  004AAF30h. The second one's pixels land in the film's own rows.
- **With the driver's DCI, Windows 98 SE shows none.** The player has no
  such block then. The screen's lines are 2048 bytes apart from CDBA3000h
  on, so none crosses a multiple of 64 KB. The built-in Windows has no DCI
  provider, as a Windows 98 whose driver has no DCI.
- **On the ViRGE there are none either.** Its desktop has 5 bits of green,
  not 6 (555), and the decoder's loops for that use a 32-bit `lea`. Two more
  runs there moved the block by 2F0h and 584h bytes. The first put a
  crossing at rows 44 and 144, and the film had no bar there.

The pictures and the copies of the film's block hold the film, so they
aren't in the repository.
