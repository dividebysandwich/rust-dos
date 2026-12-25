# The raster fonts of the other code pages

The CD of Windows 98 SE has raster fonts for five more ANSI code pages:
1250 (Central European), 1251 (Cyrillic), 1253 (Greek), 1254 (Turkish)
and 1257 (Baltic). LOCALE.INF puts them in the place of VGASYS.FON,
VGAFIX.FON, SSERIFE.FON, SERIFE.FON, COURE.FON and SMALLE.FON when the
regional settings are of a language with such a code page. There is no
Baltic Courier.

`rchars.c` (`RCHARS.EXE`) goes through six character sets and the faces
System, Fixedsys, MS Sans Serif, MS Serif, Courier and Small Fonts, and
creates each size that EnumFontFamiliesEx lists. It logs the size's name
and character set as they came, its metrics, and what GetCharWidth gives
for the 256 bytes. `build.sh` builds it with Open Watcom.

## The runs

Windows 98 SE (English) in 86Box, once for each code page, with the six
files of that code page from the CD's BASE4.CAB copied over the US ones
under the names that LOCALE.INF gives them:

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put RCHARS.EXE='C:\RCHARS.EXE' \
        --put vgas1251.fon='C:\WINDOWS\FONTS\VGASYS.FON' \
        ... \
        --run 'C:\RCHARS.EXE' --log 'C:\RCHARS.LOG' --done done \
        --out 1251.txt

`results-win98se-86box.txt` has the five logs one after the other,
without the lines of character sets that had no font.

## What it found

- Each log has its code page's character set alone, so the widths are
  those of its own fonts. The Baltic one has the Western Courier too.
- The sizes are those of the US fonts, but for the Cyrillic Fixedsys,
  which is 16 pixels high, and the Turkish MS Serif, which lacks 10 and
  11 pixels.
- System and MS Sans Serif's 8 points, the fonts of most dialogs, have
  the US widths for the characters from 20h to 7Eh in every code page.
  The units of such a dialog, which come from the widths of A to Z and a
  to z, are the same too.
- At other sizes some of these characters differ. The Central European MS
  Sans Serif at 12 points has 51 of them a pixel wider or narrower, and
  the Baltic MS Serif 19 pixels high has 87. In Small Fonts over 3 pixels
  high and in the two smallest sizes of MS Serif the "1" is narrower in
  each code page.
- The default character is 129 in MS Sans Serif, 127 in the Cyrillic one.
  Some fonts differ in their break character (64 in two sizes of the
  Central European and Baltic MS Sans Serif) and in their family, which
  Courier and Fixedsys give in several forms. The built-in Windows keeps
  32 and one family for each face.

`the_other_code_pages_raster_fonts_are_windows_98s` replays the log.
`table.py` writes the table in `src/win32/gdi32/raster_charsets.rs` from
it. Only measured numbers are here: the glyphs that the built-in Windows
draws are its own, fitted to these widths.

## What it doesn't show

- The fonts of a Windows 98 sold in Russian or Greek may have other
  widths than those on the English CD.
- The CD has no raster fonts for Hebrew, Arabic or Thai. The built-in
  Windows has no such locale either.
- Terminal's OEM fonts are of one width and weren't measured.
