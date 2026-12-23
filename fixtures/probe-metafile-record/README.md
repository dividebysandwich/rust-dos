# Recording a Windows metafile, and converting one

Windows Media Player 6.4's control, which LEGO Creator: Knights' Kingdom
installs, imports CreateMetaFileA and CloseMetaFile, and other programs
CopyMetaFileA, SetWinMetaFileBits, CloseEnhMetaFile and
GetEnhMetaFilePaletteEntries. `wmfrec.c` logs what they do on Windows
98 SE:

- the metafile DC: its type, its capabilities and DeleteDC;
- what each of 90 calls on it returns and records, one metafile each:
  GDI32's, and USER32's FillRect, FrameRect, InvertRect, DrawTextA,
  DrawEdge and DrawIcon;
- closing it, copying the metafile in memory and to files, and files
  that can't be made;
- SetWinMetaFileBits of one picture for nine METAFILEPICTs, then of each
  call's metafile, and the records it makes;
- the palette of an enhanced metafile.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- A setting or drawing call returns 1, and no call sets an error. Calls
  that ask the DC something fail.
- An object gets its record when it is selected, at the first free place
  of the table, and the old one its own when it is selected back.
  DeleteObject records it and frees the place. A region gets a record at
  each use.
- PolylineTo, PolyBezier, FrameRgn, ExtSelectClipRgn, SelectClipRgn of
  no region and paths have no record and fail.
- Some records have words that hold nothing: a pen's sixth, and four at
  a region's end. The log has what the memory held there.
- SetWinMetaFileBits puts a picture with MM_ANISOTROPIC, or without a
  METAFILEPICT, into a comment too, whose checksum makes the enhanced
  metafile's doublewords add up to 0.
- It makes an object only when something is drawn with it, and puts all
  away at the end. It leaves out a BitBlt or StretchBlt with a bitmap,
  an escape, and the spacing of text, which the text's advances have.
- An unbalanced SaveDC is restored at the end, after a stock font is
  selected.

## What rust-dos does

The unit tests of `src/win32/gdi32/record.rs` and `convert.rs` check the
records. These differ:

- words that hold nothing are 0;
- DrawTextA, DrawEdge and DrawIcon fail on a metafile DC;
- a call that asks a metafile DC something can leave error 6, where
  Windows leaves none;
- CreateEnhMetaFile isn't there, so CloseEnhMetaFile has no DC to close.

## Running it

`build.cmd` builds `WMFREC.EXE` in an x86 Visual Studio developer
prompt. Run it with `tools/guest_probe.py` as in `docs/guest-probes.md`:
put it at `C:\PRB\WMFREC.EXE`, read `C:\PRB\WMFREC.TXT` and wait for
`done`.
