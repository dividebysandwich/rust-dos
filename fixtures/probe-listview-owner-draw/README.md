# What an owner-drawn list view gives its parent

FireTeam shows its messages in a report list view with LVS_OWNERDRAWFIXED
and a black background. On WM_DRAWITEM its window sets the text's color and
font, and calls TextOut. `lvod.c` makes such lists with other colors, with a
selected item, a header and extended styles, and logs what the parent gets
in WM_MEASUREITEM and WM_DRAWITEM, with the state of the DC. `lvodmore.c`
goes on with the heights a parent sets, the default font's height, columns
in another order, scrolling, NM_CUSTOMDRAW, the focus, WM_PRINTCLIENT, and
hit tests of lists that are owner-drawn or not. Build them with OpenWatcom:

    wcl386 -bt=nt -l=nt_win lvod.c gdi32.lib user32.lib comctl32.lib
    wcl386 -bt=nt -l=nt_win lvodmore.c gdi32.lib user32.lib comctl32.lib

`results-win98se-86box.txt` and `results-more-win98se-86box.txt` are Windows
98 SE's logs, from 86Box.

- The DC's background mode is TRANSPARENT, and its colors are the defaults,
  black on white, whatever colors the list has and also for a selected item.
  The list's font is selected. A DC given with WM_PRINTCLIENT keeps its own
  colors.
- The list sets the mode once, before the control's CDDS_PREPAINT. Colors, a
  mode and an alignment that the parent sets there or for one item are still
  set for the next.
- A parent that asks for NM_CUSTOMDRAW for each item gets it before
  WM_DRAWITEM, with CLR_DEFAULT for both colors. What it puts there doesn't
  reach the DC. CDRF_SKIPDEFAULT leaves WM_DRAWITEM out.
- The item's rectangle is the one that LVM_GETITEMRECT gives for LVIR_BOUNDS.
  It starts at the row's left edge, also with the columns in another order
  or scrolled.
- The focused item has ODS_FOCUS and the selected one ODS_SELECTED, whether
  the list has the focus or not, and with or without LVS_SHOWSELALWAYS.
- WM_MEASUREITEM comes once, as the list is made. It has the type
  ODT_LISTVIEW, the control's id, and tmHeight of the icon titles' font plus
  1. The item, the width and the data hold what was in memory. The height
  that the parent leaves there is used, whatever it returns. With 0 the
  program ends before the list is filled and measured.
- With LVS_EX_FULLROWSELECT the first row starts 2 pixels lower, in every
  report list. The nearest pixels above it count as the row, also over the
  header.
- LVM_HITTEST over the first column's text gives LVHT_ONITEM, all three bits,
  for an owner-drawn row.

rust-dos does what the list says, but for the last two points, which are in
#5359 with the differences that lists have without LVS_OWNERDRAWFIXED too. It
gives 0 for the item, the width and the data of WM_MEASUREITEM, and keeps the
font's height if the parent leaves 0. The probe sets no colors in the lists
whose NM_CUSTOMDRAW it logs, and doesn't log that message's rectangle and
state. rust-dos gives the list's own colors, and the item's rectangle.
