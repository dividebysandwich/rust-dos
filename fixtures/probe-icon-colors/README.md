# Icons on a DC with other text and background colors

An icon's mask is a bitmap of two colors, and a blit from one turns its
bits into the text and background colors of the DC it draws on. Does
drawing an icon do that too? The settings dialog of Activision's Atari
2600 Action Pack gives its static controls white text on black, and on
rust-dos the icon in one stood on a black square (#5255).

## The program

`iconcol.c` is a Win32 program. It makes an icon of 32 by 32 whose
quarters are transparent, white, red and the inverse of the screen, once
in color and once with a mask alone, where black stands for red. It draws
them on a light gray window (C0C0C0) with the DC's colors at black on
white, white on black and blue on gray, and logs a pixel of each quarter
to `C:\PRB\ICONCOL.TXT`: DrawIcon, DrawIconEx with DI_NORMAL, DI_MASK and
DI_IMAGE, a static control given the icon by STM_SETICON, whose parent
sets the colors in WM_CTLCOLORSTATIC, and DrawCaption of a window whose
icon this is, 16 by 16 there. It also logs a DC whose colors a call
changed.

`build.cmd` builds it with the Visual Studio 2019 Build Tools.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, at 256 colors: `results-win98se-86box.txt`.
- **rust-dos** at 256 colors (`windows_color_depth=8`), main and #5255's
  fix: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What it shows

Windows 98 SE draws both icons the same with each pair of colors, in
every way, as if they were black on white, and leaves the DC's colors as
they were. On rust-dos's main the mask took the DC's colors, in 22 of the
24 lines with other colors than black on white. With the fix all lines
are the same as on Windows.
