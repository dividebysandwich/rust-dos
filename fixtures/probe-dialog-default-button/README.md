# The default button of a dialog that opens

The uninstaller of Emergency: Fighters for Life asks whether to remove the
game's folder, in a dialog whose template has no default button. Its Yes
button has the focus, and Enter has to press it. `defbtn.c` makes dialogs
from templates in memory, logs the WM_GETDLGCODE and BM_SETSTYLE that the
controls get while each opens, the look of the push buttons, the focus and
DM_GETDEFID, then presses a key and logs the WM_COMMAND it makes. The cases
vary the buttons, what WM_INITDIALOG returns and does with the focus, and
the control that has the focus, and put a dialog with buttons into another
one. `sheet.c` does the same with one page of a wizard and of a property
sheet, then with two pages or two controls, moving the focus before Enter.
`def16.c` has the main cases of `defbtn.c` in a 16-bit program.

## Results

The logs named `-win98se-86box.txt` are from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`. `defbtn` and `def16` ran as
built, which expect Windows 4.0 and 3.0, and with the version in the header
changed: `defbtn-3` to 3.10 and `def16-4` to 4.0. The last four cases of
`defbtn.c`, with a control that WM_INITDIALOG hides, ran only as built.

- If WM_INITDIALOG returns TRUE, the first control with a tab stop gets the
  focus. If it is a push button, it is the default one from then on, also
  when the template has another default button: every control loses the
  look, the focused button gets it, and Enter presses it. A button in a
  child dialog without DS_CONTROL keeps the look. DM_GETDEFID still gives
  the template's button, or IDOK.
- A control that WM_INITDIALOG hides is passed over, also when it is the
  one that WM_INITDIALOG got in wParam: the first control with a tab stop
  that is still visible gets the focus. MechWarrior 4's configuration
  utility hides its lists there, and opens with Reset Defaults as the
  default button.
- With the focus on any other control, the template's default button keeps
  the look, and Enter presses it. A check box and an owner-drawn button
  count as other controls.
- In a program that expects Windows 4.0, a button that already has the look
  as it gets the focus loses it, and DM_GETDEFID's button gets it:
  WM_INITDIALOG gave it the look or sent WM_NEXTDLGCTL, or the button is a
  default one in a child dialog.
- If the button's WM_SETFOCUS moves the focus on, the button gets the look
  all the same, and in a program that expects Windows 4.0 Enter presses
  what DM_GETDEFID names.
- If WM_INITDIALOG returns FALSE, no look changes, whatever it did with
  SetFocus. WM_NEXTDLGCTL moves the look by itself.
- In a dialog with DS_CONTROL, child or not, WM_INITDIALOG's TRUE moves no
  focus and no look. One that isn't a child still gives its first control
  the focus as it is activated. A child dialog without DS_CONTROL takes the
  focus and follows the rules above for its own buttons.
- In a program whose header expects Windows 3.x, 16-bit or 32-bit, a push
  button that gets the focus gets the look and Enter presses it too, but
  the template's default button keeps its look beside it. If the button is
  in a child dialog with DS_CONTROL, the other buttons lose it as above.
- In an ordinary dialog, an edit or rich edit control with several lines
  and no ES_WANTRETURN passes Enter on, read-only ones too: the default
  button gets the focus and is pressed. On a page of a wizard or a property
  sheet, Enter in one presses the sheet's default button if that is a push
  button of the same page. Otherwise it does nothing.
- A property sheet gives the page's first control with a tab stop the focus
  as it opens, as another page is shown and as a page refuses PSN_APPLY, or
  the tabs if the page has none, where Windows 98 SE makes the page's push
  button the default one all the same. An edit control's text is selected.
  If the control is a plain push button, it becomes the sheet's default
  button, otherwise OK does. When the default button changes, all others
  lose its look, those on hidden pages too. So a button that the page's
  template makes a default one has the look beside OK's, and Enter presses
  it, until the default button changes or Tab leaves the button.
- All of a control's text is selected, 40 lines too. An edit control still
  shows its first line then, and a rich edit control its last ones.
  EM_SETSEL from the program leaves an edit control's view as it is too
  ([probe-edit-scroll](../probe-edit-scroll/README.md)), and scrolls a rich
  edit control's to the selection.
- A page that gives another control the focus in WM_INITDIALOG or
  PSN_SETACTIVE loses it to the first one. A page change on a sheet that
  isn't active activates it.
- While the tabs have the focus, a change of the page changes neither the
  focus nor the default button. Enter then still presses the first page's
  button, and the page that is shown gets the WM_COMMAND.
- Tab from a plain push button that is the sheet's default one to an edit
  control leaves the button the look, and Enter presses it.
- A click on another tab leaves the tabs without the focus, unless they had
  it.
- An answer to PSN_APPLY of 1, 2, 5 or -1 refuses it, and the sheet stays
  open.
- A wizard's page gets the focus in the same way. If the control isn't a
  plain push button, the wizard's own default button is the default one
  again, and it gets the focus itself on a page with only a static control.
- PSM_SETWIZBUTTONS makes a button the wizard's default one: Finish with
  PSWIZB_FINISH, else Next with PSWIZB_NEXT, else Finish in a wizard with
  PSH_WIZARDHASFINISH, else Back, and Cancel without any. If a push button
  has the focus, the page's, Cancel or another of the wizard's own, or
  nothing in the active wizard has it, the default button gets it. An edit
  control or a check box keeps it, and so does another window that is
  active. So an installer's page that turns the buttons off while it copies
  files has the focus on Cancel, and Next gets it once it can be pressed
  again.
- The next page has the default button that was set last. Next on the last
  page gives the page's first control the focus again, and Back on the
  first page changes nothing.
- A page that refuses PSN_KILLACTIVE stays, and so does the focus.
- If PSM_SETWIZBUTTONS or a change of the page leaves the default button's
  id as it is, that button gets the look back, which Tab may have moved. The
  sheet's other buttons lose it, and a page's button keeps it.
- PSM_SETFINISHTEXT makes Finish the default button. It gives it the focus
  from Next and Back, which it hides, and from nothing else.
- On a property sheet with tabs, which has no Back, Next or Finish,
  PSM_SETWIZBUTTONS for Back and Next makes Cancel the default button, and
  it gets the focus from a push button.
- A dialog that a page opens has its own default button.
- A program that disables the focused Next with EnableWindow leaves nothing
  with the focus.

The logs named `-rust-dos.txt` are rust-dos's. The focus, the looks,
DM_GETDEFID and what Enter does are the same in every case of `defbtn` and
`def16`. That of `def16` equals Windows 98 SE's line for line, and those of
it and of `sheet` aren't kept. In `sheet`'s, these differ:

- The default button keeps its look while another window is active.
- A page without a tab stop never makes its push button the default one.
- The first line in view of a rich edit control whose text is selected can
  be another one. EM_SETSEL for all of it ends 2 characters earlier.

In `defbtn`'s, these messages differ:

- A rich edit control's answer to WM_GETDLGCODE lacks DLGC_WANTTAB (2).
- When an edit control with several lines passes on Enter, and when Tab
  leaves it, Windows asks more controls for their code, and takes the look
  from the default button and gives it back. rust-dos doesn't.
- With WM_NEXTDLGCTL, and with a WM_SETFOCUS that moves the focus on, some
  messages come in another order.
