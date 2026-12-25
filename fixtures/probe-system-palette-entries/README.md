# GetSystemPaletteEntries on desktops with and without a palette

A program can ask GetSystemPaletteEntries for the 256 colors of the screen
on a desktop of 16 bits a pixel too (#5303). `syspal.c` calls it and its
relatives on desktops of 16, 24, 32 and 8 bits, for the screen, a memory
DC, a window and no DC, and logs the results, the last error and the
entries. `sysmore.c` goes on with palettes of the program's own, other
kinds of DC, handles that are no DC, each value of SetSystemPaletteUse, and
the screen while 3dfx's Glide 2 is open. `sys16.c` is a 16-bit program that
asks the same of the desktop it starts on. Build them with OpenWatcom:

    wcl386 -bt=nt -l=nt_win syspal.c gdi32.lib user32.lib
    wcl386 -bt=nt -l=nt_win sysmore.c gdi32.lib user32.lib
    wcl -bt=windows -l=windows sys16.c

`results-win98se-86box.txt`, `results-sysmore-win98se-86box.txt` and
`results-sys16-win98se-86box.txt` are Windows 98 SE's logs, with a Voodoo3
in 86Box, whose driver has no mode of 24 bits.

- On a desktop without a palette all 256 entries are colors: the halftone
  palette's (CreateHalftonePalette), with the 20 static ones at the ends.
  The other 236 have the flags PC_NOCOLLAPSE (4).
  A palette of the program's own in the DC changes none of them.
- With no buffer the call gives the number of entries of the palette
  selected in the DC, 20 for the stock one, at every depth. With a buffer it
  gives the number of entries that it copied.
- For no DC, a handle of another kind and a metafile's DC it gives 0 and
  leaves the buffer and the last error alone.
- GetSystemPaletteUse and SetSystemPaletteUse give 0 (SYSPAL_ERROR) on a
  desktop without a palette, and GetDeviceCaps' SIZEPALETTE is 0. On a
  desktop with one, SetSystemPaletteUse gives the use it had. 3, 0 and 99 leave
  SYSPAL_STATIC as it is; they weren't tried from SYSPAL_NOSTATIC, which
  rust-dos keeps too.
- While Glide is open on a desktop of 256 colors, the screen has 16 bits, no
  palette and the halftone colors. rust-dos does so once Glide's mode is
  Windows' mode (#5351).

On the desktop of 8 bits the log doesn't show where the 236 other colors
come from. No program needs to have realized them: entries 100 and 200 are
the same in the first 8-bit mode after Windows started, before any
realization, on an S3 ViRGE (`results-win98se-boot16-86box.txt` in
`fixtures/probe-ddraw-exclusive-palette`).
