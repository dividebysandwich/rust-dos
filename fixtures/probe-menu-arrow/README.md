# The arrow of an item that opens a submenu

Where Windows draws the arrow in a popup menu, and how wide a popup of
texts is. Chessmaster 4000 Turbo draws an arrow of its own in its
owner-drawn items, and Windows draws its arrow next to it or over it.

## The program

`odarrow.c` is a Win16 program. It shows popup menus of three items, the
second and the third with a submenu and the third greyed, owner-drawn at
several heights and as text, and with one of them selected. It writes the
last 24 columns of each popup's window, a character for each pixel. Then it
shows popups of two texts and writes their size, and each text's width in
8-point MS Sans Serif, and the size of popups with an owner-drawn item and
an owner-drawn separator. It writes to `C:\PRB\ODARROW.TXT`. `build.sh`
builds it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`. A few popups closed
  before the program could read them, so they have no picture.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

- The arrow is 4 pixels wide and 7 high in an item of any height. It starts
  10 pixels from the item's right end. Its top is 3 pixels below the item's
  top, plus half of the height over 15. A low item cuts it off.
- In an owner-drawn item that is greyed the arrow is still in the menu
  text's colour. In one of text it is grey, with a white one a pixel to the
  right and below unless the item is selected.
- A popup of texts is 2 pixels wider when no item has text after a tab.
- An owner-drawn item in a popup with texts or a plain separator takes part
  in its width as a text would that ends a pixel before it: the room for an
  arrow and for the texts after a tab comes on top.
- An owner-drawn separator is as high as its owner asks, like any other
  owner-drawn item.
