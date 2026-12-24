# 08h in a menu item's text

`\a` in a resource script's MENUITEM leaves the byte 08h in the item's
text: the resource compiler of Visual Studio 2019 makes "Pause", 08h, "F3"
of `"Pause\aF3"`. (It drops one at the start of a text.) The game menu of Activision's Atari 2600 Action Pack (#5253) has it
before the names of the keys. This probe records what Windows 98 SE makes
of it, in popup menus and on a menu bar.

## The program

`menutext.c` builds as a Win16 program and as a Win32 one. It opens popup
menus of three items and gives a window menu bars of three, and reads the
pixels of each back. For each item it writes the runs of columns that have
text, with gaps of up to 5 pixels closed, then what GetMenuString and
GetMenuState say, with 08h as `^` and a tab as `>`. It writes to
`C:\PRB\MENUTEXT.TXT`, the Win32 one to `C:\PRB\MENUTX32.TXT`. A timer
measures the popup while it is open, and Escape closes it.

The last four bars are made by LoadMenuIndirect from a template like a
resource's. The Win16 program makes them only when there is a file
`C:\PRB\TEMPLATE`, since rust-dos has no 16-bit LoadMenuIndirect (#5295).

`build.sh` builds the Win16 program with Open Watcom 2.0 beta (the build
of 2026-10-01), and `build.cmd` the Win32 one with the Visual Studio 2019
Build Tools.

## Where it ran

The Win32 program's results have `-32` in their names.

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`, run with that
  file, and `results-win98se-86box-32.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt`, `results-rust-dos-branch.txt` and
  their `-32` ones.

## What Windows 98 SE does

A Win16 and a Win32 program get the same.

- In a popup menu, the text after an 08h ends where the longest left text
  would end, 2 pixels more to the right. The text after tabs starts 6
  pixels after that. The item's width counts its whole text, the 08h
  included.
- A popup item that starts with 08h shows nothing of its text, only what
  follows a tab.
- On a menu bar, an 08h at the start of an item's text isn't shown and
  doesn't move the item to the right end, whether the item is a command or
  opens a submenu, and whether AppendMenu, InsertMenu or a template made
  it. MF_HELP does move it.
- With `Edit^x` on a bar, nothing shows after "Edit". The text left of it
  runs on to column 27 instead of 21, so the "x" seems to end just left of
  the item. "Help" comes 8 pixels later than after a plain "Edit".
- A tab inside a bar item's text and what follows it aren't shown and take
  no room.
- GetMenuString gives the 08h back, also from the start of the text, and
  GetMenuState has no MF_HELP then.

rust-dos differs in these points (#5296):

- A popup menu without a tab is 2 pixels narrower, with and without an
  08h.
- In a popup item with a tab and then an 08h, Windows also draws something
  between the text and the tab's column. rust-dos doesn't.
- A bar starts a pixel further left, with and without an 08h.
- On a bar, the item after one that starts with 08h is 3 pixels nearer on
  Windows.
- On a bar, an 08h or a tab inside an item's text and what follows it are
  drawn after the text before it, and a tab and its text take room.

The runs also differ by a column or two where a letter's slanted stroke
begins, as the "A" of "Alt+X" does.
