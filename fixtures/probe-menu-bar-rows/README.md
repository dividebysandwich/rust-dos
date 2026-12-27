# A menu bar in several rows

How Windows lays out a menu bar whose titles don't fit beside each other.
The smallest layout of Chessmaster 4000 Turbo has its bar in four rows.
rust-dos kept every bar in one, so the titles past the window's right edge
couldn't be reached with the mouse.

## The program

`barwrap.c` is a Win32 program. It makes windows with several menu bars,
gives each a number of widths, and writes the client area and the place
GetMenuItemRect gives each item. For some it also writes what WM_NCHITTEST
gives and which colours are drawn down a column of the window, and presses
keys in the bar and writes WM_MENUSELECT and where the popups open. Last it
puts each of the bitmaps that Windows has numbers for (HBMMENU_SYSTEM, 1,
to HBMMENU_POPUP_MINIMIZE, 11) on a bar. It writes to `C:\PRB\BARWRAP.TXT`.
`build.cmd` builds it with the Visual Studio 2019 Build Tools.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- An item goes to a new row when fewer than 10 pixels would be left to its
  right. MF_MENUBREAK and MF_MENUBARBREAK start a new row too, and nothing
  is drawn for the second.
- A bitmap starts one pixel below the top of its row.
- A maximized MDI child's icon is 20 pixels wide and its three buttons 18
  each, which is SM_CXMENUSIZE, SM_CYMENUSIZE and SM_CXSIZE here. Only the
  first of these has MF_HELP. The log doesn't show which button that is.
  They go when the child is restored.
- A row is SM_CYMENU less one pixel high, and one line follows the last.
  Only a tall bitmap at the end of the bar makes its row higher. The client
  area starts below that, also in a window with no height left for it.
- The items from the first with MF_RIGHTJUSTIFY on are placed from the
  right end backwards, each up to the next one, also when that one is in
  another row. An item that would move to the left stays where it was.
- GetMenuItemRect gives the new places as soon as the menu changes. The
  client area follows with DrawMenuBar.
- WM_NCHITTEST gives HTMENU in all rows. AdjustWindowRect counts one row.
- Left and Right go through the items in order, from row to row, and a
  popup opens under its item's own row. Home and End do nothing on the bar.

In both runs on Windows 98 SE the first list of keys stopped after one
Right, with the same keys going on in the later lists. That list settles
nothing here.

## What rust-dos still does differently

- A bitmap that ends the bar makes its row as high as itself and one pixel
  more. Here it is cut off where the row ends.
- A title that starts with a backspace is 3 pixels wider than on Windows 98
  SE.
- A tall bitmap with an item after it is drawn at least one line further
  down than here (the case with a bitmap 50 pixels wide, at 150 wide).
- A bar of "One", an item with one of Windows' numbered bitmaps that
  InsertMenuItem puts at place 1, and "Two", which AppendMenu adds after it:
  the item at place 1 is 18 pixels wide here, and looks like the bitmap. On
  Windows 98 SE it is 33 wide and has the pixels of the text "Two". The log
  has no item's type or text, so it doesn't show where the bitmap went.
- The system menu of a maximized MDI child has 7 items here and 9 on
  Windows 98 SE, as the high byte of the icon's state says.
- The sizing corners of the window reach at least 20 pixels along its top and
  bottom edges on Windows 98 SE (HTTOPLEFT and HTBOTTOMLEFT). Here HTTOP
  and HTBOTTOM start before that.
- The program ran without a taskbar in rust-dos, so its maximized window is
  28 pixels higher, and its caption shows another icon.
