# A help file's font without a size

The |FONT table of a help file gives each font its size in half points.
Where it is 0, how high does WinHelp draw the text? The links in the help
of Activision's Atari 2600 Action Pack have such a font, and on rust-dos
they were a few pixels high and couldn't be read (#5254).

## The program

`helpfont.c` is a Win32 program. It opens the help file `C:\PRB\ANY.HLP`
and writes to `C:\PRB\HELPFONT.TXT` where the topic window has rows that
aren't empty: the first and the last row of each line of text, how many
they are, and the columns they span. The underline of a link counts where
no empty row is above it.

`build.cmd` builds it with the Visual Studio 2019 Build Tools. The runs
used the game's PITFALL.HLP, which isn't here. Its font table has ten
fonts: number 4 is Arial of size 0, without bold or underline, and the
others are of 10, 12 and 14 points. The first topic has headings of 14
points and links in font 4 under them.

It also logs how high five fonts are for five heights given to CreateFont,
and how wide they draw "How To Play".

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and #5254's fix: `results-rust-dos-main.txt` and
  `results-rust-dos-branch.txt`.

## What it shows

Windows 98 SE draws the links in font 4 ("Shortcut Keys" and the others) 15
pixels high with their underline and as wide as a font that CreateFont makes
for a height of 0: "Shortcut Keys" takes 96 columns. On rust-dos they were 5
pixels high with the gap around them, since the viewer made the font 1 pixel
high.

A heading of 14 points is 115 columns wide ("rows 84 to 101"). 14 points are
18.7 pixels, and main cut them to 18, which gives 109 columns. Rounded to 19
they are 115, as on Windows.

With the fix each line of the topic has as many columns as on Windows. The
margins, the space between the lines and the gap over an underline differ,
as they did on main.
