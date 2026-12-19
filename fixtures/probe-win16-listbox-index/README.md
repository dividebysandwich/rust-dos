# A list box's and a combo box's index of -1

NFL Football for Windows (#4017) clears one list of its Open dialog
when the other gets the focus, with LB_SETCURSEL and wParam FFFFh. This
probe records what a list box and a combo box do with an index of -1,
FFFFh in a Win16 program's 16-bit wParam, and with one past the end.

## The program

`lbindex.c` makes a list box (`LBS_NOTIFY`), a list box with
`LBS_EXTENDEDSEL`, one with `LBS_MULTIPLESEL` and a drop-down list combo
box, each with the items "a", "b" and "c" and the item data 100h, 101h
and 102h. It sends each message and writes a line with what it returned
and the state after it: the selection, the count, the top item, the
caret, the item data, the selected items or the text's length. Built for
Win16 it sends FFFFh, and for LB_SETSEL `MAKELPARAM(0xFFFF, 0)`; built
for Win32 it sends -1. It writes to `C:\PRB\LBINDEX.TXT` (Win16) or
`C:\PRB\LBIDX32.TXT` (Win32), and with the command line `stay` stays in
Windows.

After the line `-- more` it makes more controls, 40 pixels high, and
writes the selection, the count of selected items, the top item, the
caret and the anchor after each message: list boxes of six items with
`LBS_EXTENDEDSEL` and `LBS_MULTIPLESEL`, an empty list box, a combo box
of each kind, one with `ANSI_VAR_FONT` and an owner-drawn one, whose
owner leaves WM_MEASUREITEM's answer as it is. For a combo box it writes
its window's height and CB_GETITEMHEIGHT of -1 and of 0. Only the Win16
build sends LB_SETSEL with lParam `MAKELPARAM(1, 1)` and
`MAKELPARAM(2, 0xFFFF)`.

Both were built with Open Watcom C 2.0 beta (December 2026):

    wcl -bt=windows -l=windows -zW lbindex.c
    wcl386 -bt=nt -l=nt_win -fe=lbidx32.exe lbindex.c

## Where they ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, started from WIN.INI's `run=` line by the
  script: `results-win16-win98se-86box.txt` and
  `results-win32-win98se-86box.txt`. The two are the same, line for
  line.
- **rust-dos**, main at e96785906 with #4685 on it, which adds a game
  fix for NFL Football's clock and nothing these calls reach, through
  the same script: `results-win16-rust-dos-main.txt`.
- **rust-dos**, this pull request's branch, through the same script:
  `results-win16-rust-dos-branch.txt` and
  `results-win32-rust-dos-branch.txt`.

    rust-dos-lock shared --name probe-lbindex -- \
        python tools/guest_probe.py --kind windows --image w98se.img \
        --put 'lbindex.exe=C:\PRB\LBINDEX.EXE' \
        --run 'C:\PRB\LBINDEX.EXE stay' --log 'C:\PRB\LBINDEX.TXT' \
        --done done --out results-win16-win98se-86box.txt \
        --rust-dos RUST-DOS --rust-dos-out results-win16-rust-dos.txt

## What Windows 98 SE does

The Win16 and the Win32 results are the same, line for line, but for the
two lines that only the Win16 build writes. A Win16 program's FFFFh is
-1, as a Win32 program's -1 is, for every message here but
LB_SETANCHORINDEX, where both give LB_ERR in a list with items:

- LB_SETCURSEL and CB_SETCURSEL with -1 return LB_ERR (-1) and leave no
  item selected; a drop-down list combo box's field empties. One past
  the end, or 8000h, returns LB_ERR and keeps the selection.
- LB_SETSEL returns LB_ERR in a single-selection list and changes
  nothing. In an `LBS_EXTENDEDSEL` and an `LBS_MULTIPLESEL` list, -1
  (FFFFh in lParam's low word, or -1 in all of lParam) selects or
  unselects every item and returns 0, also in an empty list. With TRUE
  and an item's index it moves the caret and the anchor to an item that
  wasn't selected, and scrolls it into view from a caret elsewhere; it
  moves the caret to an item already selected too, where the anchor was
  on that item already. With -1 it leaves the caret, and in an
  `LBS_MULTIPLESEL` list so does FALSE with a selected item. The probe
  doesn't show the anchor in the other cases (#4704). A Win16 program's
  index is lParam's low word: `MAKELPARAM(1, 1)` selects item 1.
- LB_SETITEMDATA and CB_SETITEMDATA with -1 give every item the data
  and return 1, also in an empty list. With -2, LB_SETITEMDATA returns
  LB_ERR.
- In a list with items, LB_SETTOPINDEX with a negative index returns
  LB_ERR and keeps the top item, and with one at or past the end returns
  LB_ERR.
- LB_SETCARETINDEX with -1, in a single-selection list with nothing
  selected or a multiple-selection list, returns 0, takes the caret off
  every item (LB_GETCARETINDEX then returns -1) and scrolls the first
  item into view, also from a caret further down. With -2 it returns
  LB_ERR.
- In a list with items, LB_SETANCHORINDEX with -1 returns LB_ERR. With
  an item above the top one, the list scrolls up to it.
- LB_GETCURSEL of a new, empty `LBS_EXTENDEDSEL` list gives its caret,
  0.
- LB_GETSEL, LB_GETTEXTLEN, LB_GETTEXT, LB_GETITEMDATA, LB_DELETESTRING,
  CB_GETLBTEXTLEN, CB_GETITEMDATA and CB_DELETESTRING with -1 return
  LB_ERR and change nothing. LB_INSERTSTRING with -1 adds the string at
  the end.
- CB_GETITEMHEIGHT with -1, and only -1, gives the selection field's
  height: 18 in the system font, with list items of 16, and 15 in
  `ANSI_VAR_FONT`, with items of 13. With -2 it gives the items'
  height. CB_SETITEMHEIGHT with -1 sets the field's height and returns
  0, for heights up to 255; 256 returns CB_ERR. A drop-down or
  drop-down list combo box's window is 6 pixels higher than the field.
- In the owner-drawn combo box, whose owner doesn't answer
  WM_MEASUREITEM, the field is 18 and the items 16, as in the others.

On main, a Win16 program's FFFFh reached the controls as 65535 for every
message here but LB_GETTEXT and LB_INSERTSTRING, an index past the end:
LB_SETCURSEL FFFFh kept the selection, which is #4017.

## What the branch does

The Win16 and the Win32 results of the branch are the same as Windows
98 SE's, line for line, but for the owner-drawn combo box's items: 20
on the branch, where Windows 98 SE gives 16. That is the height that
the built-in Windows offers in WM_MEASUREITEM, which this change
doesn't touch (#4701).
