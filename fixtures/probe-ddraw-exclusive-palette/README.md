# Whose colours the DAC has in DirectDraw's exclusive mode

`palprb.c` asks what a GDI palette realization does to the hardware
palette while a program holds DirectDraw's exclusive mode in 320x200 with
8 bits a pixel (#2120). It starts as a launcher with a window and a green
logical palette, and starts itself again as the game, which sets the mode
and a red DirectDraw palette. Then the launcher realizes its green palette,
paints, and realizes a yellow one that the system palette doesn't have; and
the game realizes a blue GDI palette in its window, the same one again, and
once more on the primary surface's DC. After each step the log has the
call's result, entries 5, 100 and 200 of the DAC, read through ports 3C7h
and 3C9h, and the same entries of the system palette. It does all of it on
the desktop as it is and on one of 640x480 with 256 colours.

Built with `build.cmd` (Visual Studio 2019 Build Tools, x86).

`results-win98se-86box.txt` is from Windows 98 SE (4.10.2222 A, DirectX
6.1a) in 86Box 6.0 on the standard machine of `tools/guest_probe.py`, whose
desktop has 256 colours already, so its first half isn't a high-colour
desktop. `results-rust-dos.txt` is from the built-in Windows of main
04f0aad06.

What Windows 98 SE shows:

- The launcher's realizations never change the DAC or the entries of the
  system palette that the log has, though they return 1, 41h, EBh or ECh.
- The game's own realization does change the DAC, exclusive mode or not,
  when it changes the system palette: all three entries turn blue.
- The same realization again, or on the primary's DC, changes no entry of
  the system palette and leaves DirectDraw's colours in the DAC.
- Setting the mode leaves the system palette's colours in the DAC, and
  leaving exclusive mode puts them back.

So a realization writes to the DAC the entries of the system palette whose
colour it changes, and no others. The count in "after 1.5 s" (paints,
WM_PALETTECHANGED and WM_QUERYNEWPALETTE, a byte each) can change from run
to run.
