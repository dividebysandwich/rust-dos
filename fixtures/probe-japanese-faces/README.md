# Which font a name gets, and the Japanese Windows' TrueType faces

The Tower II (1998) draws the labels of its tools with a Japanese face,
asked for with `OUT_TT_PRECIS`, and ends with an assertion if the text comes
out wider than it reckons with. This probe shows which font Windows 98 SE
takes when a program asks for one it doesn't have, on an English and a
Japanese system, and how large the Japanese system's own faces are.

`faces.c` is a Win32 program that writes `C:\PRB\FACES.TXT`, ended by
`done`. Build it with MinGW-w64:

```
i686-w64-mingw32-gcc -O1 -mwindows -o faces.exe faces.c -lgdi32
```

Run it with `tools/guest_probe.py` (`docs/guest-probes.md`).
`results-win98se-86box.txt` is the log of an English Windows 98 SE in 86Box
6.0, `results-win98se-jp-86box.txt` that of a Japanese one. The Japanese
names in them are in code page 932. The sizes of Terminal in them change
from one run to the next.

## A name no font has

- In `DEFAULT_CHARSET`, or a character set no font has, Windows takes a
  raster font that has just the size asked for. Without a family it is MS
  Serif for most, Small Fonts for an em below 10 and a cell up to 11 pixels,
  and MS Sans Serif for four cell heights from 20. It is MS Sans Serif or
  Small Fonts for `FF_SWISS`, MS Serif alone for `FF_ROMAN`, and Courier,
  Fixedsys or Terminal for a fixed pitch. The size is the em's for a height
  below 0 and the cell's for one above. No height gives the font of 16
  pixels to the em. The Japanese Windows has System at 18 without a family,
  and for a fixed pitch Small Fonts below 12 and Fixedsys at 18.
- Any other size, a width other than the font's own average, bold, and
  `OUT_TT_PRECIS` give a TrueType font: Tahoma, Times New Roman for
  `FF_ROMAN` and Lucida Console for a fixed pitch. Bold at -13 gives System
  for pitch 0 and `FF_SWISS`. `OUT_STROKE_PRECIS` gives Modern, and the
  other output precisions change nothing.
- `ANSI_CHARSET` and the character sets of the TrueType fonts (Greek,
  Turkish, Baltic, Russian and Central European) give a TrueType font at
  any height but 0: Times New Roman, Arial for `FF_SWISS`, Courier New for a
  fixed pitch. An empty name in `ANSI_CHARSET` is treated as in
  `DEFAULT_CHARSET`, unless `OUT_TT_ONLY_PRECIS` is asked for.
- The Japanese Windows does the same, with MS P Gothic, MS P Mincho and MS
  Gothic (MS Mincho for `FF_ROMAN` with a fixed pitch) as the TrueType fonts
  of `DEFAULT_CHARSET`, and Arial for `FF_SWISS`. Bold ones are Arial,
  Times New Roman and Courier New for most pitches and families. In
  `SHIFTJIS_CHARSET` it gives the Japanese faces at every size, for the
  names of fonts without the character set too, such as Arial and MS Sans
  Serif. Only for `FF_SWISS`, `FF_SCRIPT` and `FF_DECORATIVE` do System and,
  for a fixed pitch, Fixedsys come first, at heights around theirs. For
  `FF_SWISS` without a fixed pitch these are -16 to -24, 16 to 24 and 0, and
  Small Fonts comes first at -8, the only size below 9 that was asked for.
  The others were asked for at -16 alone. `Tms Rmn` stays itself there.
- `Helv`, `Helvetica`, `Tms Rmn` and `Times` give MS Sans Serif, Arial, MS
  Serif and Times New Roman. `MS Shell Dlg` gives MS Sans Serif on the
  English system and nothing of its own on the Japanese one.

## The Japanese faces

- The five faces have 256 units to the em, an ascent of 220 and a descent
  of 36, each rounded by itself: 32 pixels to the em give 33. The half-width
  characters of MS Gothic and MS Mincho are half an em wide, the full-width
  ones an em. The kana, the Latin letters and the punctuation of the other
  three have widths of their own, and all kanji an em.
- Other sizes' widths are those at 256 pixels to the em, scaled and
  rounded, but for 168 characters at 9 to 20 pixels.
- MS Gothic, MS P Gothic, MS Mincho and MS P Mincho are known by their
  Japanese names alone. "MS Gothic" in ASCII is a name no font has. A name
  after "@" is the same face for vertical text. "Standard Gothic", in
  Japanese, is a raster font that calls itself MS Gothic.
- One font serves for bold and italic. Bold makes each character a pixel
  wider and has an overhang of 1, which the extent of a text has once more.
- `GetCharABCWidths` takes the two bytes of a character as its code, the
  lead byte in the high one. Two bytes that are no character are an em
  wide, and a lead byte alone is as wide as a byte without a character.
- MS Sans Serif, MS Serif and Courier have `ANSI_CHARSET` alone there,
  System, Fixedsys and Small Fonts `SHIFTJIS_CHARSET` too.
- `DEFAULT_GUI_FONT` and the fonts of captions, menus, messages and icons
  are MS UI Gothic, 12 pixels to the em and not bold. A dialog that asks
  for MS Sans Serif, MS Shell Dlg or Helv gets MS Sans Serif in
  `ANSI_CHARSET`. The character set in an extended template changes
  nothing.
- `GetCharWidth` and `GetGlyphOutline` take the two bytes too.
  `GetCharWidth32` fails.
- An edit control gives each character the font's own width, a bold one
  without the overhang.

## What rust-dos does differently

- On a system that isn't Japanese, a name no font has gets MS Sans Serif, MS
  Serif or Courier at every size and in every character set of theirs, and
  so on a Japanese system in `ANSI_CHARSET`. In `DEFAULT_CHARSET` a Japanese
  system takes the raster font that Windows takes at each size, but for
  Modern, Terminal at 22 pixels and a width that is the font's own average.
- Courier and Fixedsys have a cell of any height, where Windows has them
  13, 16 and 20 pixels and 15 pixels high. MS Sans Serif and Courier
  without a height are 13 pixels high, where Windows gives 20 and 16.
- `Helvetica`, `Tms Rmn`, `Times` and `Arial Bold` are MS Sans Serif without
  a family, where Windows gives Arial, MS Serif, Times New Roman and Arial.
- Terminal is in `OEM_CHARSET` at every size there. System is bold in both
  its character sets.
- System is 16 pixels high in both its character sets, where Windows has it
  and Fixedsys 18 pixels high in `SHIFTJIS_CHARSET`.
- The Hebrew, Arabic and Thai character sets are missing. A name no font has
  gets MS Sans Serif, MS Serif or Courier in them, where Windows gives Times
  New Roman, Arial, Courier New and, for Thai, Tahoma.
- `GetCharWidth32` gives what `GetCharWidth` does.
- `EM_POSFROMCHAR` for the second byte of a character gives the place after
  it, where Windows gives one inside it for most fonts.
- `EnumFontFamiliesEx` lists each Japanese face once and without the names
  that start with "@".
- It has no Tahoma, Lucida Console, Comic Sans MS, Symbol, Webdings,
  Wingdings and Marlett. Asked for by name, they are MS Sans Serif or the
  raster font of the pitch and family, and a Japanese face in
  `SHIFTJIS_CHARSET`, where Windows keeps Symbol. Where Windows takes one of
  them for an unknown name, a Japanese face or Arial stands in.
- Its glyphs for the Japanese faces are its own: Latin letters from
  Liberation, the others from the font in `C:\WINDOWS\FONTS` or Unifont, set
  into these widths. The 168 characters have the scaled width, a pixel off
  for most. A face asked for after "@" is the one without it: its text
  stays upright, and `GetTextFace` leaves the "@" out.
- "Standard Gothic" is a name no font has.
- A Japanese system draws Japanese text in the faces that have
  `ANSI_CHARSET` too, such as MS Sans Serif and Arial, where Windows gives
  accented letters.
- Asked for by name in `DEFAULT_CHARSET`, Small Fonts is in `ANSI_CHARSET` at
  every size, where Windows has some sizes in `SHIFTJIS_CHARSET`. It has the
  Western sizes in both.
- Bold text in the raster fonts has no overhang, so its extent is a pixel
  shorter than here.
