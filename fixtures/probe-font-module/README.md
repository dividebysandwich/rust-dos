# AddFontResource with a module's handle

A Win16 program can give AddFontResource and RemoveFontResource a module's
handle in the low word of the name. Chessmaster 4000 Turbo adds the fonts of
its menus and boards this way.

## The program

`fontmod.c` is a Win16 program. It copies the system's `COURE.FON` to
`C:\PRB\ZOURE.FON` with another face name, loads the copy with LoadLibrary
and adds and removes it by its module and by its file. Then it does the same
with the .FOT file of a copy of `ARIAL.TTF`, and by module with the system's
own `COURE.FON`. After each call it writes the result, how many sizes of the
face GDI lists, the face a font of that name gets, and the module's usage
count. It writes to `C:\PRB\FONTMOD.TXT`. `build.sh` builds it with Open
Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.
  The built-in Windows' own `COURE.FON` holds no fonts, so these runs had a
  Windows 3.1 one put in its place.

## What Windows 98 SE does

- With a module's handle, AddFontResource adds the fonts of the module's
  file and gives their number. This module's instance is the same handle.
- Adding the same file again gives 1, whether by the module or by the file's
  name, and takes one more RemoveFontResource to undo.
- GDI holds the module while its fonts are added: its usage count is one
  higher, and it stays loaded after FreeLibrary.
- A handle of a module without fonts, such as USER's or the program's own,
  and one that is no module's give 0.
- A file added by its name while its module isn't loaded loads it, and
  RemoveFontResource frees it.
- The module of a .FOT file gives 1, each time, and the font is there. GDI
  doesn't hold this module, and RemoveFontResource with it gives 0 and
  leaves the font.
- The module of one of Windows' own font files gives 1 and is counted and
  held in the same way. RemoveFontResource takes the system's own use away
  too, and gives 0 from then on.

rust-dos doesn't load the module of a file added by its name. It never
takes the system's own use of a file away: there RemoveFontResource gives 0
one call earlier. And it doesn't count one of Windows' own files added by
its name, though it does by its module. The Windows 3.1 `COURE.FON` of these
runs isn't one of its own fonts, so its module gives the 3 it holds.
