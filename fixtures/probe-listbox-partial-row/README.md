# A list box whose last row fits only in part, on Windows 98 SE

The Tower II (OPeNBooK, 1998) names the plugins that are too old for it in
a list box with LBS_NOINTEGRALHEIGHT. In rust-dos the list drew the whole
of its last row, a part of it over the dialog under the list.

`partial.c` makes list boxes of 100 pixels with rows of 16 or 20: plain,
with a border, LBS_NOSEL, owner-drawn, of several columns, and with
several selections. It logs the clip box that WM_CTLCOLORLISTBOX and
WM_DRAWITEM see, counts the pixels drawn outside the list on a pink
window, and logs what scrolls the list. An owner that draws each item 6
pixels too large on every side shows the clipping as well.

Build it with MinGW-w64:

    i686-w64-mingw32-gcc -O1 -mwindows -o partial.exe partial.c -lgdi32

It writes `C:\PRB\PARTIAL.TXT`, ended by `done`. Run it with
`tools/guest_probe.py` (`docs/guest-probes.md`).
`results-win98se-86box.txt` is the log of an English Windows 98 SE in
86Box 6.0.

- **Drawing.** Nothing is drawn outside the list's client area, by the
  list or by an owner that tries. WM_PAINT and WM_PRINTCLIENT clip the DC
  to the client area before WM_CTLCOLORLISTBOX. The one that
  WM_ERASEBKGND sends sees the DC as it came, which reaches over the
  parent (CS_PARENTDC).
- **A DC that comes with WM_PAINT or WM_PRINTCLIENT** keeps this clipping
  and the text colors, and gets its own font back.
- **LB_SETCURSEL** scrolls the item wholly into view, in every kind of
  list, and also when it has the caret already.
- **LB_SETCARETINDEX** does so when lParam is FALSE. When it is TRUE, and
  for LB_SETSEL, an item that shows in part stays where it is. An item
  further down ends up in the part of a row at the end of the list. In a
  list of whole rows, of several columns or with LBS_OWNERDRAWVARIABLE it
  comes wholly into view.
- **LBS_NOSEL.** LB_SETCURSEL returns the index and scrolls,
  LB_GETCURSEL gives it, and clicks and the arrow keys change it. No row
  is drawn as selected, but the one with the caret has the focus
  rectangle.
- **LBS_OWNERDRAWFIXED** asks the owner once, as the list is made, with
  WM_MEASUREITEM for item 0. A combo box with CBS_OWNERDRAWFIXED asks for
  item -1, its field, and then for item 0.
