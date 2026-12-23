# When a combo box's list opens and closes

`combo.c` (`COMBO.EXE`) opens and closes the list of a drop-down list and
of a drop-down combo box with `CB_SHOWDROPDOWN`, clicks, presses that are
dragged onto the list, F4, Enter, Escape and by taking the focus. In each
notification that the owner gets, and after each step, it logs whether the
list is open (`CB_GETDROPPEDSTATE`), whether it is visible, where it is
and who has the capture. It does so with eight owners: one that does
nothing, one that resizes the combo box in CBN_DROPDOWN as Borland's VCL
does (hidden and shown again with two `SetWindowPos`), one that fills the
list there, one that moves the combo box there, one that opens the list
again in CBN_SELCHANGE, one that opens it itself in CBN_DROPDOWN, and two
that close it or move the combo box in CBN_SELENDOK and CBN_SELENDCANCEL.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-combo-dropdown/combo.exe='C:\COMBO.EXE' \
        --run 'C:\COMBO.EXE' --log 'C:\COMBO.LOG' --done done \
        --timeout 600 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0.

## What it found

- At CBN_DROPDOWN the list isn't open: `CB_GETDROPPEDSTATE` gives 0, the
  list is hidden and nothing has the capture. It opens once the owner has
  answered, with the size and the items that the combo box then has.
- At CBN_SELENDOK and CBN_SELENDCANCEL the list is still open and visible.
  It is closed at CBN_CLOSEUP, and at the CBN_SELCHANGE after a click.
- A press of the mouse button gives the combo box the capture once the
  list is open, and the list gets it when the button goes up. So an owner
  that hides the combo box in CBN_DROPDOWN, which takes the capture away,
  doesn't stop a drag onto the list. `CB_SHOWDROPDOWN` gives the capture
  to the list at once.
- An owner that opens the list in CBN_DROPDOWN gets CBN_DROPDOWN again,
  and one that closes it in CBN_SELENDOK or CBN_SELENDCANCEL gets
  CBN_SELENDCANCEL again.
- A click outside a list that is closed but still has the capture gives
  CBN_SELENDCANCEL alone, and releases the capture.
- Giving a combo box whose list is open another width closes the list
  without a notification. Another height alone leaves the list open, and
  the combo box has that height until CBN_CLOSEUP.

In the first section, "drop-down list, plain", the probe lost the focus at
`CB_SHOWDROPDOWN 1`, so that owner has no result for it. The other owners
do.

These differences are left in the built-in Windows (#5042):

- A hidden list is at 0, 24, where Windows moves it to -54, -49.
- The list of a drop-down combo box keeps its selection while the button
  is down, where Windows has none (-1).
- A combo box whose list is open keeps the height of its text area when
  the owner gives it another height.
- An owner that gives the combo box the same size again in CBN_DROPDOWN
  doesn't get the hidden list laid out again.
- A click outside the list releases the capture before CBN_SELENDCANCEL,
  where the list still has it on Windows.
- An owner that opens the list again in CBN_SELCHANGE gets the new item
  selected, where Windows selects the item of the old text.
- On Windows, destroying a drop-down combo box that has the focus sends the
  owner CBN_SETFOCUS, CBN_SELENDCANCEL and CBN_KILLFOCUS once more.
