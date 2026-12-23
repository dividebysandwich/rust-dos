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

Build it with `build.sh`. `results-win98se-86box.txt` is its log on Windows
98 SE (English) on 86Box 6.0, run with `tools/guest_probe.py`:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-menu-bar-rebuilt/barmenu.exe=C:\BARMENU.EXE' \
    --run 'C:\BARMENU.EXE' --log 'C:\BARMENU.LOG' --done done \
    --work WORK --out results-win98se-86box.txt
```

In WM_MENUSELECT's flags (the log is in hexadecimal), 90 is an item of the
bar with a menu, 8000 is added when the mouse selected it, and FFFF is the
message at the end.

## Results

- In WM_ENTERMENULOOP, the bar that the window has afterwards is the one
  used. A click opens the menu of the item under it in that bar. A letter
  opens the item that has it, and F10 selects the first.
- With no bar left then, a click or a letter ends in WM_MENUSELECT with FFFF
  and WM_EXITMENULOOP. F10 goes on to the system menu.
- From WM_INITMENU on, that menu is used for as long as it exists, also when
  the window has another bar or none: its items open at their places in it,
  and WM_MENUSELECT names it.
- A bar destroyed in WM_INITMENU ends the tracking. After a click the window
  gets WM_MENUSELECT with FFFF and WM_EXITMENULOOP, and after a letter or
  F10 neither.
- In an earlier run, the case that destroys the bar first and uses a letter
  opened the new bar's menu. That run logged no handles. In this one the new
  bar has another handle, and no menu opens.
- A bar destroyed in WM_INITMENUPOPUP: the item was selected before it, and
  the menu doesn't show. The window gets WM_MENUSELECT with FFFF and
  WM_EXITMENULOOP.
- An owner-drawn item that changes keeps its place. It isn't measured again
  before the bar is drawn.
- The system menu opens after it was put back in either message.
- When Right goes to another menu, or Esc closes one, the window gets
  WM_MENUSELECT for the item of the bar whose menu closed, then for the next
  one.

The built-in Windows makes the menus 81 pixels wide, Windows 98 SE 83.
