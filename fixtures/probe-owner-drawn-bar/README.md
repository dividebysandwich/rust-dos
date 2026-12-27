# When an owner-drawn menu bar is measured

When Windows asks a window the sizes of the owner-drawn items of its menu
bar, and what it does with them. Chessmaster 4000 Turbo draws its frame
itself and never passes WM_NCPAINT on. rust-dos measured the bar only
there, so the game's titles had no width, and a click on GAME opened the
menu of LOOK/FEEL.

## The program

`odbar.c` builds as a Win16 program and as a Win32 one. It creates a window
with a bar of owner-drawn items, shows it, and calls SetMenu, AppendMenu,
DrawMenuBar, ModifyMenu and SetWindowPos on it. For each step it writes the
WM_NCCALCSIZE, WM_NCPAINT, WM_NCACTIVATE, WM_MEASUREITEM and WM_DRAWITEM
that the window gets, with a bracket around what DefWindowProc sends, and
where the client area is. The Win32 one also writes where GetMenuItemRect
puts the items. It does this for items of several heights, and for windows
that don't pass WM_NCPAINT, WM_NCCALCSIZE or both to DefWindowProc. It
writes to `C:\PRB\ODBAR.TXT`, the Win32 one to `C:\PRB\ODBAR32.TXT`.

`build.sh` builds the Win16 program with Open Watcom 2.0 beta (the build of
2026-10-01), and `build.cmd` the Win32 one with the Visual Studio 2019
Build Tools.

## Where it ran

The Win32 program's results have `-32` in their names.

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt` and
  `results-win98se-86box-32.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt`, `results-rust-dos-branch.txt` and
  their `-32` ones.

## What Windows 98 SE does

- DefWindowProc measures the items as it answers WM_NCCALCSIZE, for a
  hidden window too. It measures one that AppendMenu added since as it
  paints the bar for WM_NCPAINT.
- It measures an item once. SetMenu, DrawMenuBar and ModifyMenu don't make
  it ask again: an item that ModifyMenu gives another ID and data keeps its
  width. An item whose owner answers 0 by 0 isn't asked about again either.
- GetMenuItemRect measures an item that AppendMenu just added.
- An item is as wide as the owner asked for, plus 12. The bar's height
  doesn't depend on the items'.
- A bar in a second window keeps the sizes the first one gave, and each
  window's bar is laid out for its own width.
- An owner-drawn separator on a bar is measured and drawn like the other
  items, greyed and disabled.
- itemWidth in WM_MEASUREITEM is whatever was in memory; itemHeight is 13.

The branch does the same, apart from three things. Windows 98 SE gives the
state 80h (ODS_INACTIVE) for the items of an inactive window, and rust-dos
doesn't. When the owner resizes the window as it is asked, Windows 98 SE
asks for the same item again meanwhile, and rust-dos goes on with the next.
The third is a window that keeps WM_NCCALCSIZE for itself, which has no room
for its bar. There, Windows 98 SE's GetMenuItemRect lays the items out at
the window's top left corner, and rust-dos gives empty rectangles. That
window also gets a WM_NCPAINT as it is shown and as it is made wider on
Windows 98 SE, and none in rust-dos.
