# Recording a Windows metafile, and converting one

Windows Media Player 6.4's control, which LEGO Creator: Knights' Kingdom
installs, imports CreateMetaFileA and CloseMetaFile, and other programs
CopyMetaFileA, SetWinMetaFileBits, CloseEnhMetaFile and
GetEnhMetaFilePaletteEntries. `wmfrec.c` logs what they do on Windows
98 SE:

- the metafile DC: its type, its capabilities and DeleteDC;
- what each of 92 calls on it returns and records, one metafile each:
  GDI32's, and USER32's FillRect, FrameRect, InvertRect, DrawTextA,
  DrawEdge and DrawIcon;
- closing it, copying the metafile in memory and to files, and files
  that can't be made;
- SetWinMetaFileBits of one picture for nine METAFILEPICTs, then of each
  call's metafile, and the records it makes;
- PlayMetaFile of each call's metafile into a bitmap of 128x100: the pixels
  it draws, and the DC's objects, clip region, mapping, position and modes
  after it;
- what the calls that write an old value into the metafile have there;
- the palette of an enhanced metafile.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- A setting or drawing call returns 1, but for the flood fills (0) and
  FillRect and FrameRect (C0Eh). Only GetTextMetricsA sets an error, 87.
  Calls that ask the DC something fail.
- An object gets its record when it is selected, at the first free place
  of the table, and the old one its own when it is selected back.
  DeleteObject records it and frees the place. A region gets a record at
  each use.
- PolylineTo, PolyBezier, FrameRgn, ExtSelectClipRgn, SelectClipRgn of
  no region and paths have no record and fail.
- Some records have words that hold nothing: a pen's sixth, and four at
  a region's end. The log has what the memory held there.
- SetWindowOrgEx and its like write 1 and 0 as the old value.
- Deleting a stock object records nothing.
- PlayMetaFile puts the clip region back at the end. The mapping, the
  position and the modes stay as the records left them, and the objects are
  those of before.
- A BitBlt or StretchBlt from a memory DC, of 4x2 pixels of one bit, is
  recorded with its bitmap, but playing it draws nothing.
- SetWinMetaFileBits puts a picture with MM_ANISOTROPIC, or without a
  METAFILEPICT, into a comment too, whose checksum makes the enhanced
  metafile's doublewords add up to 0.
- It makes a pen, brush or font only when something is drawn with it, and
  puts all away at the end. It leaves out a BitBlt or StretchBlt with a
  bitmap, an escape, and the spacing of text, which the text's advances
  have.
- An unbalanced SaveDC is restored at the end, after a stock font is
  selected.

## What rust-dos does

`results-rust-dos.txt` is its log. The records and what playing them draws
are the same, but for these:

- words that hold nothing are 0;
- DrawTextA, DrawEdge and DrawIcon fail on a metafile DC;
- FillRect and FrameRect return 1, where the log has C0Eh;
- MoveToEx writes 1 as the old position's x, where the log has 40h;
- a call that fails on a metafile DC leaves error 6 (DrawIcon 1414), where
  Windows leaves none or 87. GetPixel gives FFFFFFFFh and not 0, and
  GetTextExtentPoint32A writes nothing, where Windows writes a width;
- playing a BitBlt or StretchBlt from a memory DC draws the bitmap;
- ExtTextOutA without a box draws 114 pixels and not 113, as the font is
  another;
- converted text has the same width, but its advances are rounded at other
  letters, and with widths of its own its bounds end after the last letter's
  width and not after the letter's shape;
- a converted StretchDIBits or SetDIBitsToDevice has the bitmap's 40 bytes
  of header, where Windows writes 12Ch;
- CreateEnhMetaFileA gives no DC, as nothing is recorded yet. Its log is
  from a build without the function.

## What isn't in the log

Bitmaps of more than one bit a pixel, and patterns with other text and
background colours than black and white; converting text in a selected font,
a line after MoveToEx or a pattern brush; text after SetTextCharacterExtra,
SetTextJustification or SetTextAlign; a region used twice, or one of several
rectangles; playing a metafile that makes objects into a metafile DC; and
FillRect with a system colour's number. No program is known that needs any
of these. #5109 keeps the list.

## Running it

`build.cmd` builds `WMFREC.EXE` in an x86 Visual Studio developer
prompt. Run it with `tools/guest_probe.py` as in `docs/guest-probes.md`:
put it at `C:\PRB\WMFREC.EXE`, read `C:\PRB\WMFREC.TXT` and wait for
`done`.
