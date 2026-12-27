# A Win16 program's words of a window

What GetWindowWord and SetWindowWord do with each negative index in a
16-bit program. The lists of Chessmaster 4000 Turbo call
SetWindowWord(hwnd, GWL_STYLE, 0x0511) while they are created, and the
game then asks for the list's parent.

## The program

`winword.c` is a Win16 program. For a child, an owned popup and an
overlapped window it writes the word of each index from -2 to -24, and
then sets each word of a new window. It writes the messages the call sent,
the old and the new word, and the window's styles, ID, parent, procedure
and instance after it. It writes to `C:\PRB\WINWORD.TXT`. `build.sh` builds
it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- `GWL_STYLE` (-16) is the low half of the style. Setting it leaves the
  high half, so a child stays a child, and sends no WM_STYLECHANGING or
  WM_STYLECHANGED.
- `GWL_EXSTYLE` (-20) reads the low half of the extended style, but
  setting it changes the low half of the plain style and gives that half's
  old value.
- `GWL_EXSTYLE` has `WS_EX_WINDOWEDGE` (0x100) for a captioned window, for
  GetWindowLong too, though the program is marked for Windows 3.0.
- `GWW_ID` (-12) can be set on a child. On a window with a menu it reads as
  the menu's handle, and on another as 0; setting it changes nothing there.
- The word at -4 reads as the offset of the window procedure. Setting it,
  or the words at -2, -10, -14 and -18, gives 0 and changes nothing.
- `GWW_HWNDPARENT` (-8) changes the parent or owner.

## What rust-dos still does differently

- Changing a child's parent sends other messages than on Windows 98 SE.
- A word past the window's extra bytes reads as 0 here. Windows 98 SE gives
  what its memory holds there.
