# Blits of negative size that have no source

`patneg.c` logs which pixels PatBlt draws when its width or height is
negative, and whether the other calls that fill a rectangle without
reading a source draw the same ones. It builds as a Win32 program
(`PATNEG.EXE`) and as a Win16 one (`PATNEG16.EXE`).

The Big One draws the black line along its toolbar's last row with
`PatBlt(dc, 0, height, width, -1, BLACKNESS)`, and the line has to end up
in the row above `height`.

Each line names the target, the call, the start and size it took, and
then what it returned and the columns and rows that changed in an area of
12 by 8 pixels. The targets are a window, a bitmap of the screen's format,
a monochrome one and a 24-bit DIB section. The calls are:

- PatBlt at 12 sizes and with 4 operations, and through mappings that
  flip one axis or both;
- BitBlt with PATCOPY, without a source DC and with one that holds a
  monochrome bitmap;
- StretchBlt with PATCOPY from that DC, at the target's size, mirrored,
  and from a source of twice the size, which reaches past the bitmap;
  and without a source DC, with the error that leaves;
- FillRect and InvertRect of a rectangle that runs backwards;
- PatBlt, and BitBlt and StretchBlt with and without a source DC, played
  from a metafile, and in the Win32 build PatBlt from an enhanced one;
- BitBlt and StretchBlt with a source DC again, from a memory DC's own
  1 by 1 bitmap, a monochrome bitmap and, in the Win32 build, a 24-bit
  DIB section: inside it and past its edge, at its size, from twice the
  size and from no size, and into a target scaled by 2 or flipped;
- both with a source that isn't a DC.

The `record` lines, of the Win32 build, have what BitBlt and StretchBlt
with BLACKNESS return on a metafile DC, the words of the records they make
and what those draw, and then what a StretchBlt record without a bitmap,
made by hand, draws.

`toolbar` is the row that The Big One's call paints in a client area 100
pixels high.

## Results

`results-win98se-86box.txt` and `results-16-win98se-86box.txt` are from
Windows 98 SE in 86Box, on `tools/guest_probe.py`'s standard machine with
an S3 ViRGE at 8 bits a pixel. `results-rust-dos-main.txt` and
`results-16-rust-dos-main.txt` are from ce42e7794, whose GDI code is
main's at 10fee1159. `results-rust-dos-branch.txt` and
`results-16-rust-dos-branch.txt` are from the branch that corrected these
blits.

- PatBlt of a negative size covers the pixels before its start, without
  the start: at 4 with width -3 columns 1 to 3. A mapping that flips an
  axis turns a positive size round the same way, and a negative one back.
  This is the same for every operation and target.
- FillRect, InvertRect, and BitBlt without a source DC do the same, and
  so do PatBlt and that BitBlt from a metafile.
- With a source DC, BitBlt and StretchBlt go by the source, though the
  operation reads nothing from it:
  - At the source's size in device pixels, they do the same as PatBlt
    from a bitmap to the window and to both kinds of bitmap, and from the
    DIB section into the DIB section, wherever the source lies.
  - Between a DIB section and one of the others, a negative size is a
    mirrored copy. It covers the start pixel and those before it: at 4
    with width -3 columns 2 to 4.
  - At another size, which a mapping that scales or flips the target makes
    too, a blit is a stretch. A negative size covers the start pixel as in
    a mirrored copy.
  - A mirrored copy and a stretch fail where the source reaches past a
    bitmap that isn't a DIB section, whichever way it runs.
  - From a source of no size they draw nothing and return 1.
- StretchBlt without a source DC returns 0, draws nothing and leaves the
  last error as it was. So do both with a source that isn't a DC.
- On a metafile DC, BitBlt and StretchBlt with a source DC record its
  bitmap, and the record plays as the call from a bitmap of that kind
  draws. BitBlt without one makes a record without a bitmap. StretchBlt
  without one returns 0 and makes no record, and such a record made by
  hand draws nothing.

One form of the probe also had sources of twice the size that lie outside
the bitmap on one side only. Windows 98 SE closed the program with an
illegal operation in those from the monochrome bitmap to the window, and
from the 1 by 1 bitmap one of 16 such stretches drew: mirrored both ways
from 5,0. They aren't in the probe, and rust-dos fails all of them.

The branch gives the same lines except for the first, since its screen
had 32 bits a pixel, and those of the enhanced metafile and of the 16-bit
program's metafiles: CreateEnhMetaFile and the 16-bit CreateMetaFile give
it no metafile to record in.

## Building and running

```sh
WATCOM=OPEN_WATCOM sh fixtures/probe-patblt-negative/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-patblt-negative/PATNEG.EXE='C:\PATNEG\PATNEG.EXE' \
    --run 'C:\PATNEG\PATNEG.EXE' --log 'C:\PATNEG\PATNEG.TXT' --done done \
    --out patneg-98se.txt --rust-dos RUST-DOS --rust-dos-out patneg.txt
```

`PATNEG16.EXE` writes `C:\PATNEG\PATNEG16.TXT`.
