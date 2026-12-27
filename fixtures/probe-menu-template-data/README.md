# Owner-drawn items in a menu template

What LoadMenu and LoadMenuIndirect make of a template's items with
MF_OWNERDRAW. The menus of Chessmaster 4000 Turbo come from such a
template, and the game takes each item's data (itemData of WM_MEASUREITEM
and WM_DRAWITEM) as a pointer to the item's text. In rust-dos it was 1, and
the game ended with a protection fault at the first menu.

## The program

`menutpl.c` builds as a Win16 program and as a Win32 one. It loads a MENU
and a MENUEX template, each with LoadMenuIndirect, with LoadMenu, as the
menu of a window class and as that of a dialog template, and writes what
GetMenuItemID, GetMenuState and GetMenuString say of the items. Then it
shows the popup menu with TrackPopupMenu and writes the itemID and itemData
of each WM_MEASUREITEM and WM_DRAWITEM, and what the data points to. It
writes to `C:\PRB\MENUTPL.TXT`, the Win32 one to `C:\PRB\MENUTP32.TXT`.

`templates.py` writes the templates, since a resource compiler makes no
MF_OWNERDRAW item in a MENU. They go into the programs as resources of the
type 104h, whose type it then changes to that of menus. `build.sh` builds
the Win16 program with Open Watcom 2.0 beta (the build of 2026-10-01), and
`build.cmd` the Win32 one with the Visual Studio 2019 Build Tools.

## Where it ran

The Win32 program's results have `-32` in their names.

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt` and
  `results-win98se-86box-32.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt`, `results-rust-dos-branch.txt` and
  their `-32` ones. On main the Win16 program ends at the MENUEX template,
  which rust-dos couldn't read.

## What Windows 98 SE does

- For a Win16 program, the data of an owner-drawn item is the far pointer
  to its text in the template: the one given to LoadMenuIndirect, or the
  module's resource, which stays in memory. The menu of a window class or
  of a dialog template points into the resource too. An empty text gives 0.
- An owner-drawn item with an empty text is still an item, where one that
  isn't owner-drawn is a separator. One with MF_SEPARATOR is measured and
  drawn by its owner too, greyed and disabled.
- An item that opens a popup has the popup's handle as its itemID when it
  comes from a MENU template, and its own id from a MENUEX one. hwndItem is
  the menu's handle.
- MF_BITMAP in a template makes an item with text and the flag 4000h.
- The 16-bit MENUEX template has each item's type and state in
  doublewords, its id in a word, a byte of flags and the text, with nothing
  aligned. After the text of an item with a popup comes a doubleword, the
  help id.
- A Win32 program gets a 16:16 pointer into USER's own 8-bit copy of the
  template. For LoadMenuIndirect that copy is gone by the time the menu
  shows. rust-dos gives a Win32 program 1 there.
