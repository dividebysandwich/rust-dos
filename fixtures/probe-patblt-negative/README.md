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
  1 by 1 bitmap, a monochrome bitmap, one of the screen's format and, in
  the Win32 build, a 24-bit DIB section: inside it and past its edge, at
  its size, from twice the size and from no size, and with the target, the
  source or both scaled by 2 or flipped;
- both with a source that isn't a DC;
- BitBlt and StretchBlt with BLACKNESS, DSTINVERT and PATINVERT;
- PatBlt, and BitBlt without a source DC, scaled by 2 and in MM_LOENGLISH.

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

On Windows 98 SE:

- PatBlt of a negative size covers the pixels before its start, without
  the start: at 4 with width -3 columns 1 to 3. A mapping that flips an
  axis turns a positive size round the same way, and a negative one back.
  This is the same for every operation, target and mapping.
- FillRect, InvertRect, and BitBlt without a source DC do the same, and
  so do PatBlt and that BitBlt from a metafile, and PatBlt from an
  enhanced one.
- With a source DC, BitBlt and StretchBlt go by the source, though the
  operation reads nothing from it. At the source's size in device pixels
  they fill as PatBlt does, from a bitmap to the window and to both kinds
  of bitmap, and from the DIB section into the DIB section.
- Between a DIB section and one of the others, and at another size than
  the source's, a negative size counts as a mirrored copy. It covers the
  start pixel and those before it: at 4 with width -3 columns 2 to 4.
- Such a mirrored copy or stretch fails where the source reaches past a
  bitmap that isn't a DIB section, and draws nothing from a source of no
  size. StretchBlt without a source DC fails, and so do both with a source
  that isn't a DC. On a metafile DC a source DC's bitmap is recorded, and
  StretchBlt without one makes no record.

One form of the probe also had sources of twice the size that lie outside
the bitmap on one side only. Windows 98 SE closed the program with an
illegal operation there, from the monochrome bitmap to the window, so they
aren't in the probe.

The branch covers the pixels that Windows 98 SE covers wherever Windows
draws, but for a fill recorded with a source DC in a metafile that plays
into the DIB section. Of the 1,739 lines of the Win32 build and 1,089 of
the Win16 one, main differs in 948 and 716 and the branch in 413 and 301.
What is left are the last point's calls, where the built-in GDI draws and
Windows doesn't, the words of the records, and eight return values of 2
(#5822), the screen's depth in the first line, and the metafiles that the
built-in Windows doesn't make: the enhanced one and the 16-bit program's.

## Building and running

```sh
WATCOM=OPEN_WATCOM sh fixtures/probe-patblt-negative/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-patblt-negative/PATNEG.EXE='C:\PATNEG\PATNEG.EXE' \
    --run 'C:\PATNEG\PATNEG.EXE' --log 'C:\PATNEG\PATNEG.TXT' --done done \
    --out patneg-98se.txt --rust-dos RUST-DOS --rust-dos-out patneg.txt
```

`PATNEG16.EXE` writes `C:\PATNEG\PATNEG16.TXT`.
