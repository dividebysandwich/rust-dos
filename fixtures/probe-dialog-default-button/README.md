# The default button of a dialog that opens

The uninstaller of Emergency: Fighters for Life asks whether to remove the
game's folder, in a dialog whose template has no default button. Its Yes
button has the focus, and Enter has to press it. `defbtn.c` makes dialogs
from templates in memory, logs the WM_GETDLGCODE and BM_SETSTYLE that the
controls get while each opens, the look of the push buttons, the focus and
DM_GETDEFID, then presses a key and logs the WM_COMMAND it makes. The cases
vary the buttons, what WM_INITDIALOG returns and does with the focus, and
the control that has the focus. `sheet.c` does the same with one page of a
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
- If WM_INITDIALOG returns FALSE, no look changes, whatever it did with
  SetFocus. WM_NEXTDLGCTL moves the look by itself.
- In a program whose header expects Windows 3.x, 16-bit or 32-bit, a push
  button that gets the focus gets the look and Enter presses it too, but
  the template's default button keeps its look beside it.
- An edit or rich edit control with several lines keeps Enter for itself,
  read-only ones too, so Enter does nothing on a wizard page that opens
  with the focus in one.
- On a page of a property sheet, a push button that has the focus is the
  sheet's default button. A wizard gives its own default button the focus
  when the page has only a push button.

The logs named `-rust-dos.txt` are rust-dos's. `sheet` differs in the last
point: Enter presses the sheet's OK or Finish button there. Both versions
of `def16` give the same log as Windows, line for line. `defbtn`, and
`defbtn-3` like it, differs from Windows only in the messages: every look,
focus, DM_GETDEFID and WM_COMMAND is the same. rust-dos sends fewer
WM_GETDLGCODEs and BM_SETSTYLEs when a key moves the focus from an edit
control and when WM_INITDIALOG sends WM_NEXTDLGCTL, some WM_GETDLGCODEs
come in another order, and a rich edit control's lacks DLGC_WANTTAB (2).
