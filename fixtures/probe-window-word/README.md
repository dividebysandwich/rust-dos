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
and instance after it. It sets the ID of an overlapped window, with and
without a menu, by its word and its long, to a number and to a menu. Then it
makes windows of each kind and frame, with five extended styles, and writes
what GWL_EXSTYLE gives. It writes to
`C:\PRB\WINWORD.TXT`. `build.sh` builds it with Open Watcom 2.0 beta (the
build of 2026-10-01), marked for Windows 3.0. The results with `-40` in
their names are from the same program with 0400h as the expected version in
its header (the word at 3Eh of the NE header).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt` and
  `results-win98se-86box-40.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt`, `results-rust-dos-branch.txt` and
  their `-40` ones.

## What Windows 98 SE does

- `GWL_STYLE` (-16) is the low half of the style. In a program marked for
  Windows 3.0, setting it leaves the high half, so a child stays a child,
  and sends no WM_STYLECHANGING or WM_STYLECHANGED. In one marked for 4.0
  it replaces the whole style, with both messages.
- `GWL_EXSTYLE` (-20) reads the low half of the extended style. In a program
  marked for 3.0, setting it changes the low half of the plain style and
  gives that half's old value. In one marked for 4.0 it sets the extended
  style, with both messages. No window whose extended style was set had a
  bit in its high half, so the log doesn't show what becomes of that half.
- `GWL_EXSTYLE` has `WS_EX_WINDOWEDGE` (0x100) for a window with a thick
  frame, a dialog's frame (`WS_DLGFRAME` without `WS_BORDER`) or
  `WS_EX_DLGMODALFRAME`, whatever the program asked for. A program marked
  for Windows 4.0 also sees it with a caption alone. With
  `WS_EX_STATICEDGE` one marked for 3.0 doesn't see it, and one for 4.0
  only on an overlapped window. GetWindowLong gives the same.
- `GWW_ID` (-12) is a child's ID, and an overlapped window's menu. Setting
  it to a menu gives the window that one, and to anything else takes its
  menu away. It gives the old menu, which isn't destroyed with the window
  then. GetWindowLong and SetWindowLong do the same for an overlapped
  window. A popup without a menu gives 0 and doesn't keep a number. A popup
  with a menu, a window with both WS_CHILD and WS_POPUP, a child's ID by
  SetWindowLong and a value above FFFFh aren't measured.
- The word at -4 reads as the offset of the window procedure. Setting it,
  or the words at -2, -10, -14 and -18, gives 0 and changes nothing.
- `GWW_HWNDPARENT` (-8) changes the parent or owner.

The two markings are 3.00 and 4.00. rust-dos takes a program marked for 3.10
as one for 3.0, and goes by the program that calls, not by the one that made
the window. Neither is measured.

## What rust-dos still does differently

- A popup's menu is treated as an overlapped window's. With both WS_CHILD
  and WS_POPUP the ID reads and sets the low half of the 32-bit menu handle,
  as on main (#5519).
- Changing a child's parent sends other messages than on Windows 98 SE.
- `WS_EX_WINDOWEDGE` in GWL_EXSTYLE: a program marked for 3.0 sees it in
  GetWindowWord whenever the window has a caption or a thick frame, and
  never in GetWindowLong. One marked for 4.0 never sees it in GetWindowLong
  either. It doesn't come with a later WS_THICKFRAME (#5519).
- In a program marked for 4.0, setting `GWL_STYLE` or `GWL_EXSTYLE` keeps
  WS_CLIPSIBLINGS of a top-level window and WS_EX_TOPMOST on Windows 98 SE.
  Here both go.
- A word past the window's extra bytes reads as 0 here. Windows 98 SE gives
  what its memory holds there.
