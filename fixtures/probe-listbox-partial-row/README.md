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
  to the client area before WM_CTLCOLORLISTBOX. The first one after the
  list is shown sees the DC as it came, which reaches over the parent
  (CS_PARENTDC). It comes with the background, as far as the order tells.
- **A DC that comes with WM_PAINT or WM_PRINTCLIENT** keeps this clipping
  and the text colors, and gets its own font back. A clip region that is
  in it already stays, cut to the client area.
- **LB_SETCURSEL** scrolls the item wholly into view, in every kind of
  list, and also when it has the caret already. The item that is current
  already is drawn again.
- **LB_SETCARETINDEX** does so when lParam is FALSE. When it is TRUE, and
  for LB_SETSEL, an item that shows in part stays where it is. An item
  further down ends up in the part of a row at the end of the list. In a
  list of whole rows or with LBS_OWNERDRAWVARIABLE it comes wholly into
  view. In a list of several columns the column after the last whole one
  counts as shown in part, even if the list ends before it. An item
  further on goes to the last whole column.
- **Dragging** under a list scrolls it by a row for each WM_MOUSEMOVE and
  takes the item after the last whole row, which a list of whole rows
  doesn't show. At the end of the list one more move shows the last item.
  Above the list each move takes the item that scrolls in. To the right and
  the left of a list of several columns it does the same with columns.
  LBS_NOSEL, LBS_EXTENDEDSEL and LBS_MULTIPLESEL change nothing in this.
- **LBS_NOSEL.** LB_SETCURSEL returns the index and scrolls,
  LB_GETCURSEL and LB_GETSEL give it, and clicks and the arrow keys change
  it. LB_SETCARETINDEX works until an item is current, and LB_SETSEL never
  does, also with LBS_MULTIPLESEL and LBS_EXTENDEDSEL. No row
  is drawn as selected, but the one with the caret has the focus
  rectangle.
- **LBS_OWNERDRAWFIXED** asks the owner once, as the list is made, with
  WM_MEASUREITEM for item 0. A combo box with CBS_OWNERDRAWFIXED or
  CBS_OWNERDRAWVARIABLE asks for item -1, its field, and then for item 0.
  It offers 18 pixels for the field and 16 for the items in the system
  font, and the field gets the height that the owner says.

rust-dos differs in how it asks an owner to draw: Windows sends
WM_DRAWITEM with ODA_SELECT for the items that change, before
LB_SETCURSEL returns. rust-dos draws the list again with the next
WM_PAINT, with ODA_DRAWENTIRE. In a list with LBS_OWNERDRAWVARIABLE a drag
downwards goes to the item under the ones that fit, where Windows goes one
further (heights of 20).
