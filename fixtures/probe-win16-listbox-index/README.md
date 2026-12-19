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

A Win16 program's FFFFh is -1 for every message here, as a Win32
program's -1 is:

- LB_SETCURSEL and CB_SETCURSEL with -1 return LB_ERR (-1) and leave no
  item selected; the combo box's field empties. One past the end, or
  8000h, returns LB_ERR and keeps the selection.
- LB_SETSEL with -1 (FFFFh in lParam's low word, or -1 in all of
  lParam) selects or unselects every item and returns 0. With TRUE and
  an item's index it moves the caret to the item, in an
  `LBS_EXTENDEDSEL` and an `LBS_MULTIPLESEL` list alike; with FALSE, or
  with -1, it leaves the caret.
- LB_SETITEMDATA and CB_SETITEMDATA with -1 give every item the data
  and return 1.
- LB_SETTOPINDEX with -1 or -2 returns LB_ERR and keeps the top item.
- LB_SETCARETINDEX with -1 returns 0 and takes the caret off every
  item: LB_GETCARETINDEX then returns -1.
- LB_GETSEL, LB_GETTEXTLEN, LB_GETTEXT, LB_GETITEMDATA, LB_DELETESTRING,
  CB_GETLBTEXTLEN, CB_GETITEMDATA and CB_DELETESTRING with -1 return
  LB_ERR and change nothing. LB_INSERTSTRING with -1 adds the string at
  the end.
- CB_GETITEMHEIGHT with -1 gives the selection field's height (18 here,
  with list items of 16), and CB_SETITEMHEIGHT with -1 sets it and
  returns 0.

On main, a Win16 program's FFFFh reached the controls as 65535 for every
message here but LB_GETTEXT and LB_INSERTSTRING, an index past the end:
LB_SETCURSEL FFFFh kept the selection, which is #4017.

## What the branch does

The Win16 and the Win32 results of the branch are the same as Windows
98 SE's, line for line. The probe reads the combo box's selection field
height only through CB_GETITEMHEIGHT, so it doesn't show whether the
field's window is as high as on Windows 98 SE (#4696).
