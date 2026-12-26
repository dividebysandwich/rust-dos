# A message box over a dialog that draws through GetDC

`sbprb.c` is a Win32 program built like No One Lives Forever's launcher
(#3715): a dialog without WS_CLIPCHILDREN, a transparent SS_BITMAP
static with a green picture, and a dialog procedure that paints the
static's rectangle red through GetDC on WM_PAINT. A real repaint of the
static draws the green picture over the red, and the launcher's art was
left in false colours when only the dialog repainted. The program
clicks its Advanced button, which opens a MessageBox (MB_OKCANCEL) that
covers the button and part of the static, as the launcher's one-time
warning does. It then opens a second dialog, and a second box over the
Quit button, under which it invalidates part of the dialog. Last, it
gives the Advanced button the focus, minimizes the dialog and restores
it. It logs the buttons' WM_PAINT, WM_SETFOCUS, WM_KILLFOCUS and
BM_SETSTYLE with their update regions and whether a box is on the
screen, the dialog's WM_CANCELMODE, WM_ENABLE and WM_ACTIVATE with the
window that has the focus, the update regions at each step, the focus
and the active window around the minimize, and samples of the
static's pixels (`G` green, `R` red).

`build.sh` builds `SBPRB.EXE` with MinGW-w64's i686 compiler.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box and on rust-dos,
as `C:\SBPRB\SBPRB.EXE` with its log `C:\SBPRB\SBPRB.TXT`:
`results-win98se-86box.txt` is Windows 98 SE's log,
`results-rust-dos-main.txt` main's (83c8abc2c) and
`results-rust-dos-branch.txt` the change's (97855b7e5).

What Windows 98 SE does:

- **The box shows only once the dialog's pending paints are done.**
  The Launch button, which lost the default style, and the Advanced
  button, which lost the focus to the box, paint with no box on the
  screen. When the box closes nothing under it but the Advanced button
  needs painting, and the static stays green.
- **Disabling the dialog keeps the focus where it is.** The dialog gets
  WM_CANCELMODE, WM_ENABLE and then WM_ACTIVATE (inactive) with the
  focus still on the Advanced button, and the button loses it to the
  box only after. As the box closes, the dialog gives the focus back to
  the Advanced button.
- **A minimized dialog loses the focus, and restored, gives it to its
  first button.** Minimized with the focus on the Advanced button, the
  dialog stays the active window and no window has the focus. Restored,
  it gets the focus, and its dialog procedure gives it to the Launch
  button, not to the Advanced button that had it: the control it saved
  as the box opened was forgotten once it had the focus back.

Main showed the box before those paints, so the screen it kept under
itself was stale over the buttons, and as it closed the dialog was
invalidated there and painted red over the static, which wasn't
repainted. Main also dropped the focus as the dialog was disabled, so
the dialog had none to save, and the Launch button got it as the box
closed. It sent no WM_CANCELMODE, and it left the focus on the Advanced
button through the minimize and the restore. The branch does all of
these as Windows 98 SE does.

On main the static's samples turn red after the box closes and stay
red; on Windows 98 SE and on the branch they stay green.

The rest of the logs differ in ways the change leaves alone: the box's
size and place, the BM_SETSTYLE messages the buttons get as the focus
comes and goes (and the Advanced button's repaint after them), and what
Windows 98 SE invalidates as the second box closes after part of the
dialog was invalidated under it (also the static's part under the box),
all three in #3726. The log has no WM_ACTIVATE (active) for the dialog as
it is restored, which Windows 98 SE sends and rust-dos does since (#3740).
The dialog also gets a WM_ACTIVATE (inactive) after its EndDialog in
rust-dos, which Windows 98 SE doesn't send (#797). The 86Box machine ran at
8 bits a pixel with a palette and rust-dos at 32, and Windows 98 SE's lines
before the click include its welcome window, which the probe closes.
