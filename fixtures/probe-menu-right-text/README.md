# 08h in a menu item's text

`\a` in a resource script's MENUITEM leaves the byte 08h in the item's
text. The game menu of Activision's Atari 2600 Action Pack (#5253) has it
before the names of the keys. This probe records what Windows 98 SE makes
of it, in popup menus and on a menu bar.

## The program

`menutext.c` is a Win16 program. It opens popup menus of three items and
gives a window menu bars of three, and reads the pixels of each back. For
each item it writes the runs of columns that have text, with gaps of up to
5 pixels closed, then what GetMenuString and GetMenuState say, with
08h as `^` and a tab as `>`. It writes to `C:\PRB\MENUTEXT.TXT`. A timer
measures the popup while it is open, and Escape closes it.

`build.sh` builds it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`. Two popups
  closed before the timer came and say "not measured".
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- In a popup menu, the text after an 08h ends 8 pixels before the column
  of the text after tabs, so at the right end of the longest left text.
  The item's width counts its whole text, the 08h included.
- A popup item that starts with 08h shows nothing.
- On a menu bar, an 08h at the start of an item's text isn't shown and
  doesn't move the item to the right end. MF_HELP does.
- With `Edit^x` on a bar, nothing shows after "Edit". The text left of it
  runs on to column 27 instead of 21, so the "x" seems to end just left of
  the item. "Help" comes 8 pixels later than after a plain "Edit".
- A tab inside a bar item's text and what follows it aren't shown and take
  no room.
- GetMenuString gives the 08h back, also from the start of the text, and
  GetMenuState has no MF_HELP then.

rust-dos differs in these points:

- In a popup menu, the text after an 08h ends 2 pixels further left, with
  and without a tab in the menu.
- A popup menu with an 08h and no tab is 2 pixels narrower, also when its
  widest item has no 08h. The popup with neither wasn't measured on
  Windows, so whether the 08h causes this isn't known.
- A bar starts a pixel further left, with and without an 08h.
- On a bar, the item after one that starts with 08h is 3 pixels nearer on
  Windows.
- On a bar, an 08h or a tab inside an item's text and what follows it are
  drawn after the text before it, and a tab and its text take room.

An item with both a tab and an 08h wasn't measured on Windows.
