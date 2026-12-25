# The arrow keys through IsDialogMessage

Windows Installer's pages are windows of a class of their own, and their
message loop calls IsDialogMessageA. In Fur Fighters' setup the up arrow
didn't go from "I do not accept" to "I accept" (#5065). `arrows.c` passes
each arrow key, and Tab, to IsDialogMessageA for four controls (A, B and C
in one group, D in another) and logs the messages that the window and the
controls get, the focus and the checks. It does so in a window of its own
class and in a real dialog, with radio buttons, push buttons, check boxes
and an edit control, with the controls in a group box, with a label or a
group box in place of C, with D as the default push button and a push
button E after it, and with the first control hidden or disabled. The last
line of each case also has the push buttons that look like the default
one.

`radio.c` shows when a radio button sends its parent BN_CLICKED. It gives
the button the focus with SetFocus, a mouse press and BM_CLICK, checked and
not, and sends it WM_SETFOCUS and the space bar. It logs each WM_COMMAND
and BM_GETSTATE, for both kinds of radio button, a check box and a push
button.

`focusr.c` shows which repaints leave a button's focus rectangle. After each
step it counts the label's pixels that differ from the button without the
focus.

`nested.c` has the cases that `arrows.c` leaves out: a push button with the
default one's look in a child window, shown, hidden or disabled, a key that
leaves the focus on its push button, DM_SETDEFID on a button that has the
look already, Shift+Tab, Tab from the window and without tab stops or
controls, and the arrow keys in message boxes.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- No window gets WM_NEXTDLGCTL, for Tab either. IsDialogMessage moves the
  focus itself, in a dialog too.
- For an arrow key the next control gets WM_GETDLGCODE with the key, then
  with 0. An edit control then gets EM_SETSEL 0, -2, and the focus moves.
- The default button's look follows. If a push button gets or loses the
  focus, every push button that looks like the default one loses that look.
  Then the focused button gets it, unless it had the look when it got the
  focus. Without one, the button that DM_GETDEFID gives gets it. With the
  focus going from one other control to another, none loses it, and the one
  that DM_GETDEFID gives gets it if it doesn't have it.
- Where the focus stays on a push button that is alone in its group and
  there is no default button, the others keep their look.
- An automatic radio button that isn't checked gets BM_CLICK at the end.
- A radio button of either kind that isn't checked sends BN_CLICKED when it
  gets WM_SETFOCUS (`radio-win98se-86box.txt`), also when it is hidden or
  has the focus already. A mouse press and BM_CLICK give the focus without
  that and send one BN_CLICKED at the end, and check boxes and push buttons
  send none for the focus. So a program with BS_RADIOBUTTONs, which gets no
  BM_CLICK, learns of the arrow key's choice from the focus.
- The focus rectangle stays through BM_SETCHECK, BM_SETSTATE, a full
  repaint and a mouse press, and goes with the focus
  (`focusr-win98se-86box.txt`).
- In a group box without WS_EX_CONTROLPARENT, Tab and the arrow keys go on
  from the box: to E after it, past the box's other controls. Where nothing
  follows, an arrow key leaves the focus, and Tab gives it to the box. In a
  box with that style the focus moves inside.
- Where the next control is a label or a group box, which take no focus,
  the focus stays. The key doesn't go on to the control after it.
- With the focus on the window itself, up has no next control and the key
  goes to the window. Down goes to the first control, inside a control
  parent too, or to the next one if that is hidden or disabled.
- A push button in a group box or another child window keeps its look, as
  IsDialogMessage doesn't look into one without WS_EX_CONTROLPARENT, even
  when the focus leaves that button (`nested-win98se-86box.txt`). Hidden
  and disabled buttons lose it, also in a hidden or disabled control
  parent.
- Tab returns 1 also when it moves the focus nowhere, as Shift+Tab with the
  focus on the window and Tab in a window without controls do. Without tab
  stops the focus stays, or goes from the window to the first control.
- A message box has its buttons first, from left to right, a Help button
  included, and the first one has WS_GROUP. Then come the icon and the
  text, with WS_GROUP too. So the arrow keys go around the buttons in that
  order.
- DM_SETDEFID for a button that has the look already takes the look away.

## What rust-dos does

`results-rust-dos.txt`, `radio-rust-dos.txt` and `nested-rust-dos.txt` are
from the build with the fix for #5065. In `arrows.c`'s 261 cases, what
IsDialogMessage returns, the focus, the checks and the default button's
look are as on Windows 98 SE, but for three:

- In "plain window, BS_AUTOCHECKBOX", the first "down" has the focus on no
  window on Windows 98 SE, which another program's window took there.
- In "dialog, BS_AUTOCHECKBOX, B an edit control, D the default", the first
  "up" and "down" leave the focus, and D has the look here. On Windows 98 SE
  it lost it before that, as DM_SETDEFID took it away.

The messages are the same in all but six other cases. Five have a
BM_SETSTYLE or a DM_GETDEFID more or less. In "dialog, BS_PUSHBUTTON, A the
default", with the focus on D, which is alone in its group, Windows 98 SE
asks A twice and then B, C and D for their kind, and rust-dos asks D, A, B
and C. In `nested.c` differ:

- DM_SETDEFID for a button that has the look leaves it, and neither it nor
  WM_NEXTDLGCTL takes the look from a button in a child window with
  WS_EX_CONTROLPARENT (#5138);
- a message box with only an OK button has IDOK as its button's ID, where
  Windows 98 SE has IDCANCEL, its icon has another ID, and its text no
  style bit 2000h (#3726).

BM_GETSTATE, asked while BM_CLICK or a mouse press tells the parent
something, has more bits on Windows 98 SE (108 for 8, 78 for 8). What the
buttons send, and when, is the same.

`focusr-rust-dos.txt` has the rectangle in the same steps as Windows 98 SE.
It has 52 pixels for 55, and 91 for 89 on a push button, as the font isn't
the same. On main each BM_SETCHECK, BM_SETSTATE and mouse press inverts it
once more, so that every other one takes it away.

On main an arrow key sends a window that isn't a dialog WM_NEXTDLGCTL,
which it doesn't follow. In a dialog main gives a label the focus, so that
no control has it.

## Running it

`build.cmd` builds the four programs in an x86 Visual Studio developer
prompt. Run each with `tools/guest_probe.py` as in `docs/guest-probes.md`:
put it at `C:\PRB\ARROWS.EXE`, read `C:\PRB\ARROWS.TXT` and wait for
`done`, and so on.
