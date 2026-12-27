# A menu bar that is made anew while its menu opens

Flight Simulator 2000 gives its window a new menu bar each time it gets
WM_ENTERMENULOOP. `barmenu.c` does the same in WM_ENTERMENULOOP, in
WM_INITMENU and in WM_INITMENUPOPUP. The new bar is drawn or not, its first
title is as wide as the old one's or wider, and the old bar is destroyed
after the new one is made or before it, or stays. Other cases change an
owner-drawn item, take the bar away, or put the system menu back
(`GetSystemMenu` with TRUE).

Each case is run by a click on the second title (or on the system menu's
button), by its letter, and by F10. The program logs WM_MENUSELECT,
WM_MEASUREITEM and WM_EXITMENULOOP, where the bar's items are and where the
menu is, then the same after Right and Down.

`barmore.c` has the cases that `barmenu.c` lacks: titles changed in place, a
window that gets its first bar, a changed system menu, a new bar after many
others were made and destroyed, and scripts of keys and pointer moves while
the menu is open. It logs the messages with the menus that they name.

Build them with `build.sh`. `results-win98se-86box.txt` is `barmenu.c`'s
log on Windows 98 SE (English) on 86Box 6.0, run with
`tools/guest_probe.py`, and `results-barmore-win98se-86box.txt` that of
`barmore.c`, run in the same way:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-menu-bar-rebuilt/barmenu.exe=C:\BARMENU.EXE' \
    --run 'C:\BARMENU.EXE' --log 'C:\BARMENU.LOG' --done done \
    --work WORK --out results-win98se-86box.txt
```

The logs of rust-dos are `results-rust-dos-branch.txt` and
`results-barmore-rust-dos-branch.txt`, from the branch of #5488, and the
same with `main` in their names, from main before it.

In WM_MENUSELECT's flags (the log is in hexadecimal), 90 is an item of the
bar with a menu, 8000 is added when the mouse selected it, and FFFF is the
message at the end.

## Results

- In WM_ENTERMENULOOP, the bar that the window has afterwards is the one
  used, drawn or not, and also when the window had none before. A click
  opens the menu of the item under it in that bar, and a letter that of the
  item that has it, at any place. F10 selects the first. With no item at the
  click, or with the letter in no title (after WM_MENUCHAR), the window gets
  WM_MENUSELECT with FFFF and WM_EXITMENULOOP.
- With no bar left then, a click or a letter ends in the same two messages.
  F10 goes on to the system menu, and without WS_SYSMENU nothing more comes.
- From WM_INITMENU on, that menu is used also when the window has another
  bar or none: its items open at their places in it, for the pointer too,
  and WM_MENUSELECT names it.
- A bar destroyed in WM_INITMENU ends the tracking. After a click the window
  gets the two messages, and after a letter or F10 neither. In
  WM_INITMENUPOPUP it ends with the two messages, and the menu doesn't show.
- A new bar can take the destroyed one's place: in `barmore.c`, which makes
  and destroys 600 menus between the two, tracking goes on in the new bar,
  by a click, a letter and F10. In `barmenu.c` it does for no case of the
  log here, and did for a letter in an earlier run. The new bar has another
  handle in all of them. So Windows seems to look only at the memory of the
  old bar, and what a program gets depends on what is there.
- Titles that change in place, or are put in or deleted, count at once in
  both messages: the click opens the item that is under it in the new
  layout. Changed in WM_INITMENUPOPUP, the menu still opens at the old
  place.
- An owner-drawn item that changes while a menu opens isn't measured again,
  also when the program calls DrawMenuBar then, and keeps its place. The
  items of a new bar that is drawn are measured.
- The system menu opens after GetSystemMenu with TRUE in either message,
  when the window had Windows' own. When the program had asked for the menu
  and changed it, this destroys that copy: in WM_ENTERMENULOOP the new one
  opens, and in WM_INITMENU or WM_INITMENUPOPUP the window gets the two
  messages. WM_INITMENU names the window's bar for the system menu too.
- When Right or Left goes to another menu, Esc closes one, or the pointer
  goes to another title, the window gets WM_MENUSELECT for the item of the
  bar whose menu closed, then for the next one. The flags have
  MF_MOUSESELECT for the click and the pointer.
- Left on the first title and Right on the last go to the system menu, and
  Left from there to the last title, Right to the first. WM_NEXTMENU comes
  first, and WM_INITMENU doesn't come again. An owner-drawn title is drawn
  unselected as the system menu gets the selection.
- With the system menu open, the pointer on a title takes the selection from
  the menu's item, and the menu stays open. With the system menu selected
  and not open, it does nothing. A click on a title opens its menu in both
  cases. Past the last title the pointer does nothing, and a click ends the
  tracking.
- When a letter opens a menu under a pointer that rests there, the menu's
  first item stays selected.

## What rust-dos does otherwise

- The system menu is 127 pixels wide, a pixel lower than on Windows 98 SE,
  which makes it 144 wide.
- CreateMenu right after DestroyMenu gives the old handle again, and
  tracking then goes on in the new bar. Made in WM_INITMENUPOPUP, its menu
  opens at the window's corner. On Windows 98 SE no menu opens in the log of
  `barmenu.c`, which does the same.
- It doesn't send WM_NEXTMENU.
- It asks the owner to draw some titles more often: twice each before
  WM_INITMENU for a new bar drawn by the window, and twice more after an item
  changed and was drawn.
- It draws an owner-drawn title selected or unselected once the next menu
  is open, and Windows before the WM_MENUSELECT.
- WM_MENUSELECT for the system menu's first item has flags 2081h, and
  2087h on Windows.
- With a title selected by F10 and no menu open, the pointer opens the menu
  of the title it goes to, and past the last title it takes the selection
  away. Windows only selects the title, and keeps it selected past the last.
- A click past the last title ends the tracking once. Windows tracks again
  for that click and ends at once, so both messages of the loop come twice.
- With Alt and a letter, and the old bar destroyed in WM_INITMENU before the
  new one is made, the window gets the end's two messages. Windows sends
  none.
