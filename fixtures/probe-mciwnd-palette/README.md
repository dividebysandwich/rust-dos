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
movies after each change. A third logs the device's id, the rectangle that
is to paint and whether painting it erased the background. It has a MIDI
file, seeks, a step, a pause, the MCI commands sent without MCIWnd to a
device in the program's own window, and one device's palette given to
another. The program needs a display of 256 colours, and writes to
`C:\PRB\MCIPAL16.TXT` or `C:\PRB\MCIPAL32.TXT`.

`build.sh` builds the Win16 program with Open Watcom 2.0 beta (the build of
2026-10-01), `build32.cmd` the Win32 one with Visual Studio 2019.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box-16.txt` and
  `results-win98se-86box-32.txt`.
- **rust-dos**, main at f69bb0662 and the branch of #5567, through the same
  script: `results-rust-dos-main-*.txt` and `results-rust-dos-branch-*.txt`.

    python tools/guest_probe.py --kind windows --image win98se.img \
        --put mcipal32.exe='C:\PRB\MCIPAL32.EXE' --run 'C:\PRB\MCIPAL32.EXE' \
        --log 'C:\PRB\MCIPAL32.TXT' --done done --work WORK \
        --out results-win98se-86box-32.txt

For rust-dos, `--no-86box --rust-dos RUST-DOS --rust-dos-set
windows_color_depth=8 --rust-dos-out FILE` take the place of `--image` and
`--out`.

## What Windows 98 SE does

- `MCIWNDM_SETPALETTE` returns 0. The window is to paint, all of it and with
  an erase. The device goes on with the palette it had, also while it plays,
  and takes the new one at the next `MCI_PLAY`, `MCI_SEEK` or `MCI_STEP`
  (only the 16-bit log has a step that worked). `MCI_RESUME` doesn't take
  it, nor a seek that fails. Until then `MCIWNDM_GETPALETTE` gives the old
  one, but after a seek or a step to a frame in the middle a paint is enough
  to take the new one.
- A handle of 0 gives the device its own palette again, in the same way.
- A number that is no handle gives MCIAVI's error 620, with the device's id
  in the high word. Nothing is to paint, and a palette that waits stays.
- A white brush is taken as a palette without entries: after the next play
  the device's palette has none.
- `MCIWNDM_REALIZE` realizes the palette the device has now, in front for 0
  and in the background for 1, and returns 0. If the palette's colours went
  to other entries of the system palette than at its last realize, the
  movie's place in the window is to paint, with an erase. The device stays
  in the background until a message realizes it in front, also for the
  plays after it.
- `WM_QUERYNEWPALETTE` does what `MCIWNDM_REALIZE` of 0 does.
  `WM_PALETTECHANGED` from another window leaves all of the window to paint,
  without an erase, whether a colour moved or not. From the window itself
  it does nothing.
- `MCI_SETVIDEO` and `MCI_REALIZE` do the same without MCIWnd.
- With no device each message returns 0, and so does `MCI_PLAY`. With a WAV
  or a MIDI file `MCIWNDM_SETPALETTE` gives 261
  (MCIERR_UNRECOGNIZED_COMMAND) and `MCIWNDM_GETPALETTE` 0.
- Closing the device, or destroying the window with it, doesn't delete the
  program's palette. Closing a device deletes its own palette, also if the
  program gave that to another device.

## Where rust-dos differs

- `MCIWNDM_GETERROR` isn't there yet and gives 0, for every command
  (#5564).
- After `MCI_PLAY` the palette is realized with the first picture, a moment
  after the call returns. The next line of the log is the same again.
- A brush given as a palette is ignored.
- A device's own palette that another one draws with stays until that one
  goes on to another palette. Windows deletes it with its device.
- A paint after a seek or a step to a frame in the middle doesn't take a new
  palette here: it waits for the next command.
- `MCI_STEP` past the last frame stays on it and gives 0 here, and takes the
  palette. The 32-bit log has 282 (MCIERR_OUTOFRANGE), and the palette still
  waits.
- In the lines from the 8-bit movie's last plays on, 36 entries of the
  system palette hold blues in Windows' 32-bit log and old greens or reds in
  its 16-bit one. Here they hold blues in both.
- `MCI_WINDOW` leaves the movie's place to paint on Windows, and that place
  is smaller than the window (24 lines of 60). Here nothing is to paint, and
  the place is the whole window.
- A device that plays in its own window, as at the end of the log, realizes
  its palette in front on Windows and in the background here.
- MPEGVideo wasn't tried.
