# AddFontResource with a module's handle

A Win16 program can give AddFontResource and RemoveFontResource a module's
handle in the low word of the name. Chessmaster 4000 Turbo adds the fonts of
its menus and boards this way.

## The program

`fontmod.c` is a Win16 program. It copies the system's `COURE.FON` to
`C:\PRB\ZOURE.FON` with another face name, loads the copy with LoadLibrary
and adds and removes it by its module and by its file. After each call it
writes the result, how many sizes of the face GDI lists, the face a font of
that name gets, and the module's usage count. It writes to
`C:\PRB\FONTMOD.TXT`. `build.sh` builds it with Open Watcom 2.0 beta (the
build of 2026-10-01).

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

The probe adds the file by its name only while its module is loaded, so it
doesn't show whether GDI loads the module otherwise.
