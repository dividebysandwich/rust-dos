# The default button of a dialog that opens

The uninstaller of Emergency: Fighters for Life asks whether to remove the
game's folder, in a dialog whose template has no default button. Its Yes
button has the focus, and Enter has to press it. `defbtn.c` makes dialogs
from templates in memory, logs the WM_GETDLGCODE and BM_SETSTYLE that the
controls get while each opens, the look of the push buttons, the focus and
DM_GETDEFID, then presses a key and logs the WM_COMMAND it makes. The cases
vary the buttons, what WM_INITDIALOG returns and does with the focus, and
the control that has the focus, and put a dialog with buttons into another
one. `sheet.c` does the same with one page of a
wizard and of a property sheet. `def16.c` has the main cases of `defbtn.c`
in a 16-bit program.

## Results

The logs named `-win98se-86box.txt` are from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`. `defbtn` and `def16` ran as
built, which expect Windows 4.0 and 3.0, and with the version in the header
changed: `defbtn-3` to 3.10 and `def16-4` to 4.0.

- If WM_INITDIALOG returns TRUE, the first control with a tab stop gets the
  focus. If it is a push button, it is the default one from then on, also
  when the template has another default button: every control loses the
  look, the focused button gets it, and Enter presses it. DM_GETDEFID still
  gives the template's button, or IDOK.
- With the focus on any other control, the template's default button keeps
  the look, and Enter presses it. A check box and an owner-drawn button
  count as other controls.
- A button that already has the look as it gets the focus loses it, and
  DM_GETDEFID's button gets it: WM_INITDIALOG gave it the look or sent
  WM_NEXTDLGCTL, or the button is a default one in a child dialog.
- If the button's WM_SETFOCUS moves the focus on, the button gets the look
  all the same, and Enter presses what DM_GETDEFID names.
- If WM_INITDIALOG returns FALSE, no look changes, whatever it did with
  SetFocus. WM_NEXTDLGCTL moves the look by itself.
- A dialog with DS_CONTROL, child or not, doesn't move the focus or a look
  as it opens, whatever its WM_INITDIALOG returns. A child dialog without
  DS_CONTROL takes the focus and follows the rules above for its own
  buttons.
- In a program whose header expects Windows 3.x, 16-bit or 32-bit, a push
  button that gets the focus gets the look and Enter presses it too, but
  the template's default button keeps its look beside it. If the button is
  in a child dialog, the other buttons lose it as above.
- In an ordinary dialog, an edit or rich edit control with several lines
  and no ES_WANTRETURN passes Enter on, read-only ones too: the default
  button gets the focus and is pressed. On a page of a wizard or a property
  sheet, Enter in one does nothing.
- On a page of a property sheet, a push button that has the focus is the
  sheet's default button. If the template makes it a default push button,
  it and the sheet's OK both have the look, the sheet's DM_GETDEFID gives
  OK, and Enter presses the page's button. A wizard gives its own default
  button the focus when the page has only a push button or a static
  control.

The logs named `-rust-dos.txt` are rust-dos's. @RUST@
