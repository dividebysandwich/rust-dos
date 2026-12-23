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
- `EM_GETCHARFORMAT` with wParam 1 gives the first selected character's
  format, and a mask without the bits of what the selected characters
  don't share. With wParam 0 it gives the format of new text, and 1.0
  then leaves the mask as it was.
- `EM_SETCHARFORMAT` changes the selected characters, all of them
  (`SCF_ALL`), or the format of new text. 1.0 gives the selection's end
  for a selection with characters and the text's length and 2 for
  `SCF_ALL`. 2.0 gives 0 for `SCF_ALL`. Every other answer is 1.
- `EM_GETTEXTRANGE` stops at the text's end. A range of 0 to -1 gives all
  of the text in 2.0 and nothing in 1.0.
- A line is as high as the highest of its characters needs. The format of
  its break counts only when the line is empty. Characters of different
  sizes stand on one base line.
- An RTF document's text has the font, size, styles, color and offset
  that its control words give. In 1.0, text before any `\f` or `\plain`
  is in System at 12 points. In 2.0 it is in the document's default font,
  or in the control's own where the document has no font table, with the
  sizes and styles that its control words give. `\plain`
  and a font number that the table lacks give the default font in both.
- `WM_SETFONT` gives all of the text the font and the window text's color
  in 1.0. In 2.0 it changes the format of new text alone.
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
- In an empty control the format given for the selection is that of the
  text that `WM_SETTEXT` puts in next in 1.0, but not in 2.0.
- 1.0 takes no size of 0 or less and makes 1638 points of a larger one.
  2.0 keeps what it is given.
- Neither `EM_SETCHARFORMAT` nor `WM_SETFONT` changes the format rectangle.
  `EM_SETMARGINS` does nothing in 1.0.
- The vertical scroll bar comes and goes as the text's formats make it
  higher or lower.
- The font table's names can have characters in hex (`\'43`).

## What rust-dos does differently

- The text of 2.0 has a CR and an LF for each break. The real control has
  a CR alone, so its character numbers after a break are lower.
- Both controls draw the selection in the highlight's colors. The real 1.0
  inverts it.
- In an empty control of 1.0 the format given for the selection is that of
  the control's own too. The real one keeps its other parts from the text
  that was there, and still gives the old format for wParam 0.
- When the text of 1.0 is typed over a selection of several formats, the
  real control gives the second character the format after the selection
  (`2-5`, `typed`).
- After `EM_SETMARGINS` in 2.0 the real rectangle's sides are those of the
  client area and the margins, and `EM_GETMARGINS` gives 0.
- In 2.0 a document without a font table keeps the color of new text until
  `\plain`. rust-dos gives it the window text's color.
- `EM_STREAMOUT` with `SF_UNICODE` gives ANSI text. That isn't measured.
- New text of 2.0 is in the control's own font, which begins at System's
  own size and not at 12 points.
- `EM_STREAMOUT` with `SF_RTF` gives nothing, and the last paragraph's CR
  and LF of 1.0 aren't there.
