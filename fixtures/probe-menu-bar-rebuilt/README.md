# A menu bar that is made anew while its menu opens

Flight Simulator 2000 gives its window a new menu bar each time it gets
WM_ENTERMENULOOP. `barmenu.c` does the same in WM_ENTERMENULOOP, in
WM_INITMENU and in WM_INITMENUPOPUP. The new bar is drawn or not, its first
title is as wide as the old one's or wider, and the old bar is destroyed
after the new one is made or before it. Each case is run by a click on the
second title and by its letter. The program logs WM_MENUSELECT, where the
bar's items are and where the menu is, then the same after Right and Down.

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

- Made anew in WM_ENTERMENULOOP, the new bar is the one used. A click opens
  the menu of the item that is under it in the new bar (the first, once
  that is wider), at the item's place there. A letter opens the item that
  has it.
- In WM_INITMENU, no menu opens. After a click the window gets only the
  WM_MENUSELECT of the end, and after a letter none.
- With the old bar destroyed first in WM_INITMENU, a letter opens the menu
  in the new bar, and a click opens none. The new bar may have the old
  one's handle then, which the program didn't log.
- In WM_INITMENUPOPUP, the item is selected in the new bar, and tracking
  ends before the menu shows.
- When Right or Left goes to another menu, or Esc closes one, the window
  gets WM_MENUSELECT for the item of the bar whose menu closed, then for
  the next one.

The built-in Windows makes the menus 81 pixels wide, Windows 98 SE 83.
