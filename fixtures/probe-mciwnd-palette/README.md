# MCIWnd's palette messages

What `MCIWNDM_SETPALETTE`, `MCIWNDM_GETPALETTE`, `MCIWNDM_REALIZE`,
`WM_QUERYNEWPALETTE` and `WM_PALETTECHANGED` do in a window of the class
MCIWndClass. Battleground: Ardennes gives its films the palette of its map
with `MCIWNDM_SETPALETTE`, so that the map keeps its colours while one
plays.

## The program

`mcipal.c` makes the window with no device, with a movie of 24 bits, one of
8 bits and a sound, which it writes itself. It sends each message and then
writes the answer, the palette that the device has
(`MCI_DGV_STATUS_HPAL`), how many colours of the program's two palettes and
of the movie's are in the system palette, whether the window is to paint,
and `MCIWNDM_GETERROR`. "The program's" palette has 200 greens, and another
one of 200 reds is realized before most steps. A second part plays the
movies after each change. It needs a display of 256 colours, and writes to
`C:\PRB\MCIPAL16.TXT` or `C:\PRB\MCIPAL32.TXT`.

`build.sh` builds the Win16 program with Open Watcom 2.0 beta (the build of
2026-10-01), `build32.cmd` the Win32 one with Visual Studio 2019.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box-16.txt` and
  `results-win98se-86box-32.txt`.
- **rust-dos**, main and this pull request's branch, through the same script
  with `--no-86box --rust-dos-set windows_color_depth=8`:
  `results-rust-dos-main-*.txt` and `results-rust-dos-branch-*.txt`.

## What Windows 98 SE does

- `MCIWNDM_SETPALETTE` returns 0 and leaves the window to paint. The device
  goes on with the palette it had, also when it paints or plays, and takes
  the new one at the next `MCI_PLAY`. Until then `MCIWNDM_GETPALETTE` gives
  the old one.
- A handle of 0 gives the device its own palette again, at the next play.
- A number that is no handle gives MCIAVI's error 620, with the device's id
  in the high word, and changes nothing.
- A white brush is taken as a palette without entries: after the next play
  the device's palette has none.
- `MCIWNDM_REALIZE` realizes the palette the device has now, in front for 0
  and in the background for 1, and returns 0. The window is left to paint
  only if the system palette changed. The device stays in the background
  until a message realizes it in front, also for the plays after it.
- `WM_QUERYNEWPALETTE` realizes it in front and returns 0.
  `WM_PALETTECHANGED` from another window only leaves the window to paint,
  and from the window itself does nothing.
- With no device each message returns 0, and so does `MCI_PLAY`. With a
  sound `MCIWNDM_SETPALETTE` gives 261 (MCIERR_UNRECOGNIZED_COMMAND) and the
  others 0.
- Closing the device or the window doesn't delete the program's palette.

## Where rust-dos differs

- `MCIWNDM_GETERROR` isn't there yet and gives 0, for every command
  (#5564).
- After `MCI_PLAY` the palette is realized with the first picture, a moment
  after the call returns. The line after it, 0.3 seconds later, is the same.
- A brush given as a palette is ignored.
- Near the end of the 16-bit log, 36 entries of the system palette that the
  movie's palette doesn't need keep greens on Windows and hold blues here.
