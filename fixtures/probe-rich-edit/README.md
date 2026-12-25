# The character formats of rich edits on Windows 98 SE

Dark Side of the Moon shows its dialogue in a Rich Edit 1.0 control. It
finds the choice under the pointer with `EM_CHARFROMPOS` and gives it
another color with `EM_SETCHARFORMAT`. `rich.c` streams RTF documents
into a control of Rich Edit 1.0 (`RICHED32.DLL`, class "RICHEDIT") and
one of 2.0 (`RICHED20.DLL`, "RichEdit20A"), and writes what the messages
that find, get and format characters give, the format and place of each
character, and how many pixels of each color the control shows.

`results-win98se-86box.txt` is its output on Windows 98 SE in 86Box 6.0
(line ends changed to LF). It was built with MinGW-w64:

```sh
i686-w64-mingw32-gcc-win32 -O1 -mwindows -Wall -o rich.exe rich.c
```

and run with `tools/guest_probe.py --kind windows`, with
`--put 'rich.exe=C:\PRB\RICH.EXE'`, `--run 'C:\PRB\RICH.EXE'` and
`--log 'C:\PRB\RICH.TXT'`.

## Results

"1.0" and "2.0" are the two controls.

- `EM_CHARFROMPOS` takes a `POINTL` in lParam and gives the character
  alone. A point packed into lParam, as an edit has it, gives 0. A point
  outside the text gives the nearest character, except that 1.0 gives 0
  above the text and the text's end below it.
- `EM_POSFROMCHAR` of 1.0 has a `POINTL` in wParam, which it fills, and
  the character in lParam, and gives 0. That of 2.0 has the character in
  wParam and gives the packed point.
- `EM_SETSEL` gives the selection's end in 1.0, and 0 in 2.0.
- `EM_GETCHARFORMAT` with wParam 1 gives the format of the first selected
  character in 1.0. In 2.0 it is that of the character at the selection's
  moving end: the last one, or the first after `EM_SETSEL` with the larger
  position first. The mask lacks the bits of what the selected characters
  don't share. With wParam 0 it gives the format of new text, and 1.0
  then leaves the mask as it was.
- `EM_SETCHARFORMAT` changes the selected characters, all of them
  (`SCF_ALL`), or the format of new text. 1.0 gives the number of
  characters selected, the text's length and 2 for `SCF_ALL`, and 2 for
  the format of new text of an empty control. 2.0 gives 0 for `SCF_ALL`.
  Every other answer is 1.
- `EM_GETTEXTRANGE` stops at the text's end. A range of 0 to -1 gives all
  of the text in 2.0 and nothing in 1.0. A range past the end, or of an
  empty text, gives an empty string. 2.0 writes nothing for a range whose ends
  are equal, and for 0 to -1 of an empty text.
- A line is as high as the highest of its characters needs. The format of
  its break counts only when the line is empty. Characters moved up or
  down make a line of 2.0 higher by that much, and don't change that of
  1.0.
- An RTF document's text has the font, size, styles, color and offset
  that its control words give. In 1.0, text before any `\f` or `\plain`
  is in System at 12 points. In 2.0 it is in the document's default font.
  Where the document has no font table it keeps the format of the first
  character that it takes the place of, but for the sizes and styles that
  its control words give. `\plain` and a font number that the table lacks
  give the default font in both, or without a font table the control's own.
- `WM_SETFONT` gives all of the text the font and the window text's color
  in 1.0. In 2.0 it changes new text, which gets the window text's color
  too, and the text that never had a format of its own.
- 1.0 shows its selection before it first has the focus, 2.0 doesn't.
  Both show it when they get the focus and hide it when they lose it.
  `EM_HIDESELECTION` hides or shows it, but 2.0 doesn't hide it while it
  has the focus.

`stream.c`, built and run the same way (`STREAM.EXE`, `STREAM.TXT`), is
about `EM_STREAMOUT`, with which the game reads the name of a saved game.
`results-stream-win98se-86box.txt` is its output.

- `SF_TEXT` and `SF_TEXTIZED` give the plain text with a CR and an LF for
  each break, `SFF_SELECTION` only the selected part, and an empty text or
  selection no call. The answer is the number of bytes taken.
- 1.0 offers all of the text in one call. When the callback takes less it
  offers the rest again, for ever if it takes nothing. What a call that
  gives an error took counts, and the error goes in `dwError`.
- 2.0 offers up to 2048 bytes a call. When the callback takes another count
  than that, or gives an error, the call doesn't count and it ends, with
  80030070h or the error in `dwError`.
- With no format 1.0 sets `dwError` to 0 and 2.0 leaves it alone.
- With all of the text selected through -1, 1.0 adds a CR and an LF for
  the last paragraph.

`change.c` (`CHANGE.EXE`, `CHANGE.TXT`) follows the formats as the text and
the control's own format change (`results-change-win98se-86box.txt`). A
line has each character with its size in points, the first letter of its
font, its effects and its color.

- An empty selection's `EM_SETCHARFORMAT` gives the format of what is put
  in there next, by `EM_REPLACESEL` or typed. It is forgotten when the
  selection moves away and back.
- Text put in place of other text has the format of the first character
  that went, and text put between two characters that of the one before.
  `EM_UNDO` brings the text back with its formats.
- A new format of new text (`EM_SETCHARFORMAT` with wParam 0) also becomes
  that of the text's first run in 1.0, wherever the selection is. In 2.0
  the text stays as it is.
- `WM_SETTEXT`'s text has the format of the first character that goes in
  1.0. A control that `WM_SETTEXT` emptied keeps the format that the text
  ended with, at the caret, for what is put in. In 2.0 the text has the
  format of new text, which `SCF_ALL` sets too and a selection of all of
  the text doesn't.
- 1.0 takes no size of 0 or less and makes 1638 points of a larger one.
  2.0 keeps what it is given.
- Neither `EM_SETCHARFORMAT` nor `WM_SETFONT` changes the format rectangle.
  `EM_SETMARGINS` does nothing in 1.0.
- The vertical scroll bar comes and goes as the text's formats make it
  higher or lower.
- The font table's names can have characters in hex (`\'43`).

`edge.c` (`EDGE.EXE`, `EDGE.TXT`) has the cases that the others leave open,
which are in the lists above (`results-edge-win98se-86box.txt`), and two
more:

- The characters of a control of one line have formats as those of others
  do.
- `EM_STREAMOUT` with `SF_TEXT` and `SF_UNICODE` gives the text in Unicode
  in 2.0 and nothing in 1.0.

`wrap.c` (`WRAP.EXE`, `WRAP.TXT`) shows where a text wraps at the window's
width: an RTF document of one paragraph in five fonts, at 8, 10, 12 and
14 points, in a control with the style and the size of the one that shows
MechWarrior 4's license (`results-wrap-win98se-86box.txt`). For each line
it gives the number of the first character, the width up to the last
character (0 for the last line) and how far down the window it is. With a
`C:\PRB\FILE.RTF` it does the same for that document's first 400 lines.

- The names `Times` and `Helvetica`, which `[FontSubstitutes]` in
  `WIN.INI` maps to Times New Roman and Arial, wrap as those do.
- The `\par` that ends the document makes no line after it.
- 1.0 and 2.0 don't wrap all lines at the same words. In Times New Roman at
  12 points the first line of 1.0 holds 80 characters and that of 2.0 75.
- The first line of 2.0 is 2 pixels lower than that of 1.0.

## What rust-dos does differently

- The `\par` that ends an RTF document makes an empty last line (#4982).
- 2.0 wraps a text where 1.0 does, and its first line is as far down as
  1.0's (#5382).
- In 1.0, Arial and MS Sans Serif at 8 points wrap some lines a word later.
  At 10 to 14 points, and in Times New Roman, all lines of `wrap.c` start
  at the same characters (#5382). In a paragraph with a hanging indent and
  a tab, lines are up to 8 pixels wider and wrap elsewhere at 12 points too,
  as the licenses of three games showed.
- The text of 2.0 has a CR and an LF for each break. The real control has
  a CR alone, so its character numbers after a break are lower.
- Both controls draw the selection in the highlight's colors. The real 1.0
  inverts it.
- When the text of 1.0 is typed over a selection of several formats, the
  real control gives the second character the format after the selection
  (`2-5`, `typed`).
- After `EM_SETMARGINS` in 2.0 the real rectangle's sides are those of the
  client area and the margins, and `EM_GETMARGINS` gives 0.
- After it gave Unicode, `EM_STREAMOUT` of the real 2.0 gives Unicode for
  `SF_TEXT` alone too.
- `EM_STREAMIN` of 2.0 answers with the CR and LF of each break counted.
- The range of a vertical scroll bar is in lines. The real one is in pixels,
  and 0 to 0 while the text fits.
- The text of 2.0 begins at the left edge of the client area, and that of
  the real one a pixel further right.
- 1.0 gives other places for characters past the text's end.
- Some pitch and family bytes differ, those of the RTF's fonts in 1.0
  among them.
- New text of 2.0 is in the control's own font, which begins at System's
  own size and not at 12 points. Windows' ANSI_FIXED_FONT, set with
  WM_SETFONT, gives 7.5 points, and 9.75 or 9 on Windows. ANSI_VAR_FONT
  gives 8.25 points in 2.0, and 9 on Windows.
- `WM_GETFONT` gives the font that `WM_SETFONT` set. The real controls
  don't.
- In 1.0 the CR of a break has the format of the text before it when
  `\par` comes after `\fs`. A font that isn't there is drawn in another
  one, with other heights and widths.
- `EM_STREAMOUT` with `SF_RTF` gives nothing, and the last paragraph's CR
  and LF of 1.0 aren't there.

The probes don't show these, and rust-dos does what fits the rest:

- In 1.0, an empty control's format, given with `EM_SETCHARFORMAT`, is that
  of the text that `WM_SETTEXT` puts in next. A default format that is set
  after `WM_SETTEXT` emptied the control leaves the kept one.
- In 2.0, a document without a font table keeps the size and the color of
  the text it takes the place of, unless it has `\fs` or `\cf`, `\cf0`
  included.
- In 2.0, `WM_SETFONT` leaves the color of text that has been formatted,
  and gives a control without any formats the window text's color.
