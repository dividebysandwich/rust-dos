# What an owner-drawn list view gives its parent

FireTeam shows its messages in a report list view with LVS_OWNERDRAWFIXED
and a black background. On WM_DRAWITEM its window sets the text's color and
font, and calls TextOut. `lvod.c` makes such lists with other colors, with a
selected item, a header and extended styles, and logs what the parent gets
in WM_MEASUREITEM and WM_DRAWITEM, with the state of the DC. Build it with
OpenWatcom:

    wcl386 -bt=nt -l=nt_win -fe=lvod.exe lvod.c gdi32.lib user32.lib ^
        comctl32.lib

`results-win98se-86box.txt` is Windows 98 SE's log, from 86Box.

- The DC's background mode is TRANSPARENT, and its colors are the defaults,
  black on white, whatever colors the list has and also for a selected item.
  The list's font is selected.
- The list sets the mode once. Colors, a mode and an alignment that the
  parent sets for one item are still set for the next.
- The item's rectangle is the one that LVM_GETITEMRECT gives for
  LVIR_BOUNDS, which starts at the row's left edge.
- WM_MEASUREITEM comes once, as the list is made. It has the type
  ODT_LISTVIEW, the control's id, and the default font's height plus 1. The
  item, the width and the data hold what was in memory.

rust-dos does the same, with 0 for the last three. Two differences are left:
with LVS_EX_FULLROWSELECT Windows starts the first row 2 pixels lower, in
every list, and it gives ODS_FOCUS for the focused item while another window
of the program has the focus.

A parent that asks for NM_CUSTOMDRAW for each item isn't measured. rust-dos
gives it the DC as it gives it to the others.
