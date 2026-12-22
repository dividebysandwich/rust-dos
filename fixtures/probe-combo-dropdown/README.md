# When a combo box's list opens and closes

`combo.c` (`COMBO.EXE`) opens and closes the list of a drop-down list and
of a drop-down combo box with `CB_SHOWDROPDOWN`, clicks, F4, Enter, Escape
and by taking the focus. In each notification that the owner gets, it logs
whether the list is open (`CB_GETDROPPEDSTATE`), whether it is visible,
where it is and who has the capture. It does so five times: with an owner
that does nothing, one that resizes the combo box in CBN_DROPDOWN as
Borland's VCL does (hidden and shown again with two `SetWindowPos`), one
that fills the list there, one that moves the combo box there, and one that
opens the list again in CBN_SELCHANGE.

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
- Resizing a combo box whose list is open closes the list without a
  notification.
