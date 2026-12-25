# Whose colours the DAC has in DirectDraw's exclusive mode

`palprb.c` asks what a GDI palette realization does to the hardware
palette while a program holds DirectDraw's exclusive mode in 320x200 with
8 bits a pixel (#2120). It starts as a launcher with a window, and starts
itself again as the game, which sets the mode and a red DirectDraw palette.

The first game ("f") runs before the launcher has realized a palette. The
launcher realizes its green palette behind it. The game realizes a blue
one, another handle of the same colours, and the first again; takes its
palette off the primary surface, and releases the surface; sets the mode it
has again, and another 8-bit mode; and realizes and animates a palette of
three entries, whose second can't be animated, after which the launcher
realizes a yellow palette with most of the system palette's entries free.

The next one ("e") has the colours of GDI's palettes in the DAC when it sets
modes, takes its palette off the primary surface and releases it, lost and
not. It then realizes palettes whose colours the system palette has
already, each with the red palette written into the DAC through port 3C9h
before it, in exclusive mode and after DDSCL_NORMAL. Another ("m") sets
modes and releases the primary surface with greys in the DAC that neither
DirectDraw nor GDI wrote, so that a driver that writes the last colours
again shows ("N of the greys"). It restores and releases surfaces that
another mode lost once their own mode is back, and sets modes after
RestoreDisplayMode and after DDSCL_NORMAL too.

The second game ("g") runs on the desktop as it is, on one with 256 colours
and on one with 16 bits a pixel, each of 640x480, and the third ("h") does
its last part with GDI palettes alone. The launcher realizes its green
palette, paints, and realizes the yellow one, and the game realizes the
blue one in its window, the same one again, and once more on the primary
surface's DC. It also realizes and animates a palette of one entry, and is
minimized and comes back, after which the launcher realizes the yellow
palette once more.

The fourth ("n") runs on the same desktops, with GDI palettes alone. It
selects a palette on the desktop, which it realizes in the mode it sets
next, and asks which entries of the system palette are free after a mode
set: a palette of one entry in the foreground leaves the others free, and
the launcher realizes a new palette behind it before and after another
8-bit mode, the same one, a mode of 16 bits a pixel and
RestoreDisplayMode.

After each step the log has the call's result, entries 5, 100 and 200 of
the DAC, read through ports 3C7h and 3C9h, the same entries of the system
palette, and how many of the system palette's 256 entries changed since the
process's last line. "N of DirectDraw's entries" counts the entries of the
DAC that are the red palette's.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

`results-win98se-86box.txt` is from Windows 98 SE (4.10.2222 A, DirectX
6.1a) in 86Box 6.0 on the standard machine of `tools/guest_probe.py`, whose
desktop has 256 colours already. `results-rust-dos.txt` is from the
built-in Windows with this change.

`results-win98se-boot16-86box.txt` is from the same install started with 16
bits a pixel. With `C:\PRB\START16.TXT` on the disk the probe first sets
that in the registry and ends; the second run, on the image the first one
left, runs the first game and "m" alone. So its log says what a game finds
when no program has realized a palette since Windows started.

All of it is from one display driver, the one Windows 98 SE has for the
S3 ViRGE. No other card's was probed. The probe starts from the desktop,
so it doesn't show what an 8-bit mode set from a text screen, over a raw
VGA mode or over Glide finds in the DAC (#5326).

What Windows 98 SE shows:

- A realization that changes a colour of the system palette puts the whole
  system palette in the DAC, exclusive mode or not, also for a palette of
  one entry. The game's own does so, and so does the launcher's in the
  background when it takes free entries ("launcher realizes yellow, most
  entries free").
- A palette that is realized for the first time and takes entries does so
  even if no colour changes: in the foreground ("a new palette of the same
  colours"), and in the background if it takes free ones ("free entries
  with its colours"). The same goes for the first realization after
  UnrealizeObject or SetPaletteEntries.
- Any other realization writes nothing, and DirectDraw's colours stay: one
  that only shares entries or static colours, or whose entries are
  PC_EXPLICIT; one in the background with no entry free, whatever it
  returns; the same palette again; and an earlier one that has its entries
  already.
- AnimatePalette writes the entries from the lowest it changes to the
  highest, the one between them that it doesn't change too, and no others.
- In exclusive mode, SetPalette(NULL) on the primary surface, and releasing
  the surface, put the system palette in the DAC at once. Neither does
  after DDSCL_NORMAL. Releasing a surface that another 8-bit mode lost
  writes nothing, in that mode or with its own mode back, and nor does
  releasing or restoring one in its own mode after a high-colour one.
- Setting the mode the display has writes nothing to the DAC and doesn't
  lose the primary surface, in exclusive mode or not.
- Another 8-bit mode writes the colours again that Windows wrote last,
  DirectDraw's or GDI's, though the surface is lost. After DDSCL_NORMAL
  those are GDI's.
- Setting an 8-bit mode on a high-colour desktop, or after a high-colour
  mode, puts the system palette's colours in the DAC, even if the lost
  primary surface has a palette still, and after RestoreDisplayMode in
  exclusive mode too. So do minimizing the game on a desktop of 256 colours
  and leaving exclusive mode. A high-colour desktop has colours of its own
  there.
- The free entries of the system palette stay free through a mode of
  another size or depth and through RestoreDisplayMode. A new palette in
  the background then takes them, which puts the system palette in the DAC.
- When the game comes back from being minimized, the DAC has its DirectDraw
  palette, before it restores the primary surface. A game without one finds
  the system palette there.
- Started with 16 bits a pixel, the first 8-bit mode has the same colours
  in the system palette as on the desktop of 256 colours, and no entry is
  free either.

The counts in "after 1.5 s" and "0.5 s on" (paints, WM_PALETTECHANGED and
WM_QUERYNEWPALETTE, a byte each) can change from run to run. So can the
palette that the system palette has at "back" in the game with GDI palettes
alone, on the desktop of 16 bits a pixel: the launcher's or the game's.

In an 8-bit mode the built-in Windows writes the DAC, and leaves it alone,
at the same steps. What differs:

- On a high-colour desktop the launcher repaints behind the game as it
  comes back from being minimized, and realizes its palette. If entries of
  the system palette are free, it takes them, and the DAC has the system
  palette at "back" instead of DirectDraw's colours (#5335). On Windows 98
  SE the covered launcher got no WM_PAINT there, in a run with a step that
  counted them, which isn't in these logs.
- The launcher realizes its palette at other moments behind the game with a
  palette of one entry: on Windows 98 SE as another 8-bit mode is set
  ("another 8-bit mode" in the fourth game), and here after
  RestoreDisplayMode on a desktop of 256 colours.
- A realization in the background returns 0 (#5303). In
  `results-rust-dos.txt` GetSystemPaletteEntries also gives other colours
  on a high-colour desktop. The built-in Windows has given Windows 98 SE's
  there since that log (`fixtures/probe-system-palette-entries`).
- Setting the mode the display has loses the primary surface (#5306), so
  its release then leaves the DAC alone. RestoreDisplayMode on a desktop
  of 256 colours and the mode's own size also loses it, and puts the
  system palette in the DAC, where Windows 98 SE keeps DirectDraw's
  colours.
- Colours that the program wrote into the DAC through its ports stay in
  another 8-bit mode (#5324).
- SetPalette on the primary surface after DDSCL_NORMAL goes through GDI's
  system palette and changes the DAC ("SetPalette after GDI's", #5315).
- After DDSCL_NORMAL, SetDisplayMode of another depth works. On Windows 98
  SE it fails, and on the high-colour desktop one of another size gives
  the desktop's depth.
- The colours and the counts of some realizations in the game that has the
  colours already, as the built-in Windows maps palettes by other rules
  there (#5315). Where it maps from scratch and Windows 98 SE doesn't, after
  ResizePalette and SetSystemPaletteUse, it also writes the DAC. What
  RealizePalette returns in the fourth game differs for the same reason.
- The first game's mode has the static colours and black in the system
  palette, with the rest of it free: the built-in Windows' desktop has 32
  bits a pixel, and no program has realized a palette. In 86Box the
  desktop of 256 colours has the colours of another palette there, and no
  entry is free. So "launcher realizes with entries free" puts the
  launcher's colours in the DAC here, by the rule that "launcher realizes
  yellow, most entries free" shows on Windows 98 SE.
- At "three entries realized" the launcher's green palette takes the
  entries that came free. It has them when the yellow one is realized,
  which then finds none.
