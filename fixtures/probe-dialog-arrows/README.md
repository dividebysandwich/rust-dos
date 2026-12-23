# The arrow keys through IsDialogMessage

Windows Installer's pages are windows of a class of their own, and their
message loop calls IsDialogMessageA. In Fur Fighters' setup the up arrow
didn't go from "I do not accept" to "I accept" (#5065). `arrows.c` passes
each arrow key, and Tab, to IsDialogMessageA for four controls (A, B and C
in one group, D in another) and logs the messages that the window and the
controls get, the focus and the checks. It does so in a window of its own
class and in a real dialog, with radio buttons, push buttons, check boxes
and an edit control, and with the controls in a group box.

## Results

`results-win98se-86box.txt` is from Windows 98 SE in 86Box, on the
standard machine of `docs/guest-probes.md`.

- No window gets WM_NEXTDLGCTL. IsDialogMessage moves the focus itself, in
  a dialog too.
- The next control gets WM_GETDLGCODE with the key, then with 0. An edit
  control then gets EM_SETSEL. After the focus the default button follows,
  as for Tab.
- An automatic radio button that isn't checked gets BM_CLICK at the end.
- With the controls in a group box without WS_EX_CONTROLPARENT the next
  control is the box, and the focus stays. In one with that style the
  focus moves.
- With the focus on the window itself, up has no next control and the key
  goes to the window. Down goes to the first control.
- In "dialog, BS_AUTORADIOBUTTON" some keys find no focus, as another
  window came to the front during the run.

## Running it

`build.cmd` builds `ARROWS.EXE` in an x86 Visual Studio developer prompt.
Run it with `tools/guest_probe.py` as in `docs/guest-probes.md`: put it at
`C:\PRB\ARROWS.EXE`, read `C:\PRB\ARROWS.TXT` and wait for `done`.
