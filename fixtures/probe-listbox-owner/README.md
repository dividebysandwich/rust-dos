# Owner-draw list boxes

What a list box asks and tells its owner, for the list boxes in
`src/win32/user32/controls/listbox.rs`, which Win16 programs use too.

`list.c`, built as a Win16 and as a Win32 program, logs each
WM_COMPAREITEM, WM_DELETEITEM and WM_COMMAND that the owner gets, and in
the first part the messages that the list gets. `results-win16.txt` and
`results-win32.txt` are from Windows 98 SE in 86Box.

- **LB_ADDSTRING in a sorted list without strings.** A binary search
  compares the middle item, (low + high) / 2, with the new one. The
  item's index and data come first, then -1 and the new data. For 0 the
  new item goes before that item. The list gets no LB_INSERTSTRING for
  it.
- **LB_FINDSTRING, LB_FINDSTRINGEXACT and LB_SELECTSTRING** in such a
  list compare the items one by one, from the one after wParam and around
  the end. -1 and the searched data come first. The first 0 ends the
  search. A wParam past the end starts at item 0.
- **WM_DELETEITEM.** A Win32 program gets it for each item whose data
  isn't 0, whether the list is owner-drawn or not. A Win16 program gets
  it for each item of an owner-drawn list, and for none of another.
  LBS_OWNERDRAWFIXED and LBS_OWNERDRAWVARIABLE do the same, with and
  without strings, and so do combo boxes. LB_RESETCONTENT and the
  window's end start with the last item.
- **The space bar** in a list with LBS_MULTIPLESEL switches the caret's
  item and sends LBN_SELCHANGE, with and without the focus and whatever
  the key's lParam is.

Unsorted lists' searches, sorted lists with LBS_OWNERDRAWVARIABLE and an
owner that changes the list in WM_COMPAREITEM aren't measured. Of the
sorted combo boxes without strings, only CBS_DROPDOWNLIST is.

The test `a_sorted_owner_drawn_list_asks_its_owner_in_the_order_of_windows_98`
in `tests/win32/win32_tests.rs` covers a list of a Win32 program.

## Running it

Build with Open Watcom, with `INCLUDE` set to its `h` and `h/win` folders
for the first command, and `h` and `h/nt` for the second:

```sh
wcl -bt=windows -l=windows -zW list.c
wcl386 -bt=nt -l=nt_win list.c -fe=list32.exe
```

Then, for each of the two on Windows 98 SE:

```sh
python tools/guest_probe.py --kind windows --image IMAGE --86box 86BOX \
    --put "list.exe=C:\LIST.EXE" --run 'C:\LIST.EXE' \
    --log 'C:\LIST.TXT' --done done --timeout 70 --work WORK --out OUT
```
