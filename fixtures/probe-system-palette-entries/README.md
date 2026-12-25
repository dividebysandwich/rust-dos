# GetSystemPaletteEntries on desktops with and without a palette

A program can ask GetSystemPaletteEntries for the 256 colors of the screen
on a desktop of 16 bits a pixel too (#5303). `syspal.c` calls it and its
relatives on desktops of 16, 24, 32 and 8 bits, for the screen, a memory
DC, a window and no DC, and logs the results, the last error and the
entries. Build it with OpenWatcom:

    wcl386 -bt=nt -l=nt_win -fe=syspal.exe syspal.c gdi32.lib user32.lib

`results-win98se-86box.txt` is Windows 98 SE's log, with a Voodoo3 in
86Box, whose driver has no mode of 24 bits.

- On a desktop without a palette all 256 entries are colors: the halftone
  palette's (CreateHalftonePalette), with the 20 static ones at the ends.
  The other 236 have the flags PC_NOCOLLAPSE (4).
- With no buffer the call gives 20 at every depth. With a buffer it gives
  the number of entries that it copied.
- For no DC it gives 0 and leaves the buffer and the last error alone.
- GetSystemPaletteUse gives 0 (SYSPAL_ERROR) on a desktop without a
  palette, and GetDeviceCaps' SIZEPALETTE 0.

On the desktop of 8 bits the log doesn't show where the 236 other colors
come from. No program needs to have realized them: entries 100 and 200 are
the same in the first 8-bit mode after Windows started, before any
realization, on an S3 ViRGE (`results-win98se-boot16-86box.txt` in
`fixtures/probe-ddraw-exclusive-palette`).
