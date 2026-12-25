# What the windows paint after a mode set

Which windows have to paint after a program sets a display mode, where the
windows above cover them whole, in part or not at all (#5335)? The built-in
Windows gave every visible window its whole area to paint, and a launcher
behind a full-screen game then realized its palette over the game's.

`modepnt.c` has a window that the "game" covers whole ("inside"), one that
reaches out of 640x480 ("edge"), and the game's popup. In some runs a fourth
is above them ("other"). After each call, and before any message, it writes
each window's update region, and after a second of messages how many
WM_PAINT, WM_ERASEBKGND and WM_NCPAINT came. Its first comment lists the
runs: three with DirectDraw's exclusive mode, and eight with
ChangeDisplaySettings.

`build.cmd` builds it. Run it as `C:\PRB\MODEPNT.EXE`: it writes
`C:\PRB\MODEPNT.TXT`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, with a desktop of 640x480 and 256 colours:
  `results-win98se-86box.txt`.
- **rust-dos** with the change: `results-rust-dos.txt`.

## What Windows 98 SE does

- From the top of the Z order down, each visible window gets its whole area
  on the screen to paint, until the windows so far cover the whole screen
  together. The ones under them get nothing. One window as large as the
  screen does it ("full", "gdi"), and so do two halves ("halves"). A small
  window above a full-screen one gets its area too ("above"), and so does
  one between them that another covers whole ("inside" in "below").
- It is the new screen that they have to cover. A game of 640x480 is enough
  as 800x600 becomes that ("fits" at RestoreDisplayMode, and "shrink").
- While a part of the screen is left free, every window paints, also one
  that another covers whole ("inside" in "small" and "gap").
- A hidden window covers nothing ("hidden").
- The windows count as they are when the mode is set. As 640x480 becomes
  800x600 in "full", the game's window still has the old size, and the
  windows under it paint. DirectDraw makes it larger after that. A window
  that has 800x600 already covers them ("large").
- RestoreDisplayMode, and the release of the DirectDraw object that set the
  mode, do the same.
- Setting the mode that the screen has, and DDSCL_NORMAL in a mode of 16
  bits, leave nothing to paint.
- A window that comes free later, as the game's is minimized or destroyed,
  has what came free to paint.

Not probed: a window with a region or WS_EX_TRANSPARENT among those that
cover the screen, and a change of the system's colours. The windows here are
of one program. A launcher that is a program of its own got no WM_PAINT
behind its game either, as the game came back, in a run of
`fixtures/probe-ddraw-exclusive-palette` that counted them.

## What rust-dos does differently

- Its desktop has 32 bits a pixel, and Windows 98 SE's here 256 colours.
- A window that another covers in part or whole gets its WM_ERASEBKGND at
  other moments.
- ChangeDisplaySettings back to the desktop's mode moves a window that
  reaches off the screen onto it on Windows 98 SE ("edge" to 390,252), and
  as 800x600 becomes 640x480 also one that was on it whole ("inside" to
  81,65 in "large"). Neither moves here.
- As the game's window is minimized or destroyed, "edge" has other parts of
  itself to paint: Windows 98 SE leaves out some of it, such as the lowest
  lines in "fits".
- The minimized game lies at 3000,3000 on Windows 98 SE, and at the bottom of
  the screen here.
