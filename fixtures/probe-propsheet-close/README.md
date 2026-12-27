# How a modal property sheet closes, on Windows 98 SE

This probe was for #5036. Earthworm Jim - Special Edition goes full
screen from its Properties sheet, and leaves full screen on
WM_ACTIVATEAPP TRUE. The built-in Windows destroyed the sheet while its
owner was still disabled, so no window of the program could be activated:
the program got WM_ACTIVATEAPP FALSE, and TRUE again when it next showed
its window. The probe asks Windows 98 SE in what order PropertySheetA
activates and enables the owner and destroys the sheet.

`pshclose.c` shows a sheet of one page, which ends the sheet itself by
posting the message that a click, a key or the program would cause. For
each case it logs to `C:\PSHCLOSE\PSHCLOSE.TXT`, with the active window,
the focus, whether the owner is enabled and whether the sheet is on the
screen:

- the activation, focus, WM_ENABLE and window position messages of the
  owner, the sheet and the program's other windows;
- the sheet's WM_COMMAND, WM_CLOSE, WM_DESTROY and WM_NCDESTROY;
- the page's notifications (PSN_KILLACTIVE, PSN_APPLY, PSN_RESET with
  its lParam, PSN_QUERYCANCEL, PSN_WIZFINISH);
- the sheet's callback, and a WH_CBT hook's HCBT_ACTIVATE,
  HCBT_SETFOCUS, and HCBT_DESTROYWND of the sheet, which comes as
  DestroyWindow starts.

The cases:

- 1 to 8: OK clicked, OK by PSM_PRESSBUTTON, Cancel, WM_CLOSE, a wizard's
  Finish and Cancel, WM_QUIT, and the page destroying the sheet.
- 9 and 10: OK and Cancel with the owner disabled by the program before.
- 11 and 22: no owner, with the focus in the program's window before, and
  with none.
- 12 and 13: a child window as hwndParent, enabled and disabled.
- 14 and 15: the sheet's window isn't made (the hook refuses it), with
  the owner enabled and disabled before.
- 16 to 21: the program has another window, which in 18 and 19 had the
  focus, and in 20 and 21 is active as the sheet closes.
- 23 to 25: a child of the owner had the focus; in 24 the page destroys
  the sheet, in 25 the child is gone.
- 26 and 27: a popup of the owner as hwndParent, and a child of that
  popup.
- 28, 29 and 36: a wizard's Finish that the page refuses once.
- 30 to 32, 39: the sheet's close box (SC_CLOSE), WM_CLOSE refused once,
  and both after PSM_CANCELTOCLOSE, where the page then clicks OK.
- 33 to 36, 40: modeless sheets.
- 37 and 38: a dialog as the owner, enabled and disabled.
- 41: the desktop window as hwndParent.
- 42 and 50: the close box while the program has disabled Cancel itself,
  modal and modeless.
- 43 and 44: WM_QUIT and Cancel with three pages, of which the first two
  were visited.
- 45 to 48: a wizard's close box and WM_CLOSE, and both after
  PSM_CANCELTOCLOSE, where the page then presses Finish. 49 is a modeless
  sheet's close box after PSM_CANCELTOCLOSE.
- 51: the page shows a message box, owned by the sheet, on
  PSN_WIZFINISH.
- 52: a child of the owner had the focus, and the owner was disabled
  before.
- 53 to 56: the owner hidden or minimized, without and with another
  window of the program.
- 57: another program is in front as the sheet closes.
- 58: the sheet in another thread than its parent.
- S1 to S9 and S12: the single calls that PropertySheetA could be making,
  made by the probe with a popup of the owner active, to tell them apart
  in the log. The popup is named "sheet" there.
- S10 and S11: WM_CLOSE to a dialog of its own, with its Cancel enabled
  and disabled.
- S13 to S18: whether Alt's release (F10's in S18) still asks for the
  menu with WM_SYSCOMMAND after WM_CANCELMODE came between the press and
  the release: none (S13), to a disabled child that is disabled again
  (S14), to the window with the focus (S15, S18), to its child (S16) and
  to its parent (S17). In S25 and S26 another window has the focus at the
  release: a child, and a popup whose owner was disabled, as a dialog's.
- S19 to S21: an owner whose window procedure doesn't pass WM_ACTIVATE on
  to `DefWindowProc`.
- S22 to S24: a disabled owner that is minimized, and `SetFocus` of an
  enabled child of a disabled window.
- S27: WM_CLOSE to a dialog without a Cancel button.

After each case the probe sets its windows back without logging.

`build.sh` builds `pshclose.exe` with MinGW-w64's i686 compiler, without
the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image. The built-in Windows ran the same program:

```
rust-dos-lock shared --name guest-probe-propsheet-close -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put pshclose.exe='C:\PSHCLOSE\PSHCLOSE.EXE' \
    --run 'C:\PSHCLOSE\PSHCLOSE.EXE' \
    --log 'C:\PSHCLOSE\PSHCLOSE.TXT' --done done \
    --out fixtures/probe-propsheet-close/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-propsheet-close/results-rust-dos.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log,
`results-rust-dos-main.txt` that of main at 407b0836c and
`results-rust-dos.txt` that of the branch.

## Results on Windows 98 SE

As a modal sheet opens:

- **The window it disables is the parent's top-level window** (12, 13,
  26, 27), before `PSCB_PRECREATE`. A child window given as hwndParent is
  left as it is. If the window is disabled already, it still gets
  WM_CANCELMODE and loses the focus, without WM_ENABLE (9, 38): that is
  what `EnableWindow(FALSE)` does to such a window (S12, and S14 for a
  child). The desktop window as the parent isn't disabled (41).

As it closes, in this order (1 to 7, 16, 18, 23):

1. **The parent is activated, still disabled,** if the sheet is the
   active window. The messages are those of `SetActiveWindow` (S1),
   and of `SetForegroundWindow` (S8), which look the same here. With
   another program in front (57) the parent isn't activated in this step
   and the other program stays in front, so it isn't
   `SetForegroundWindow`. A hidden or minimized parent is activated too
   (53 to 56), also with another window on the screen. A child
   window as the parent isn't activated (12, 27), as `SetActiveWindow` of
   one does nothing (S5, S6). With no parent (11, 22), or with another
   window active (20, 21), nothing is.
2. **The disabled window is enabled,** unless it was disabled before the
   sheet (9, 10, 15, 17, 19, 21, 38). WM_ENABLE comes then, with the sheet
   still on the screen.
3. **The window that had the focus before the sheet gets it back,** and
   with it the activation (18 to 20, 23, 24, 37). Cases 11 to 13 show
   that this is `SetFocus`: the window gets a second WM_KILLFOCUS and
   WM_SETFOCUS with itself in wParam, as in S3 and not in S1. A window
   that is gone is passed over (25), and one in a disabled owner is
   refused the focus (52, S24).
4. **The sheet is destroyed.** The program gets no WM_ACTIVATEAPP.

A sheet that the page destroyed takes steps 2 and 3 (8, 24). In 8 the
program then gets WM_ACTIVATEAPP FALSE as the sheet goes and TRUE as the
focus comes back; in 24 its other window is active in between. A sheet
that isn't made takes step 2 only (14, 15).

How each way to close a sheet gets there:

- WM_QUIT: the pages that were made get PSN_RESET with lParam 0 and no
  PSN_QUERYCANCEL (7, 43), PropertySheetA returns 0, and WM_QUIT is in the
  queue again. It isn't there yet as the pages get PSN_RESET: PeekMessage
  doesn't find it (43), and it "always retrieves WM_QUIT messages",
  whatever the filter (Win32 documentation, PeekMessageA, Remarks).
- Finish: the sheet is disabled before PSN_WIZFINISH, enabled again if
  the page refuses, and otherwise stays disabled, also a modeless one
  (5, 28, 29, 35, 36). A message box that the page shows meanwhile leaves
  the sheet disabled as it closes, and activates it (51). The case has no
  other window that the box could activate.
- WM_CLOSE: WM_COMMAND of IDCANCEL comes after it, and then
  PSN_QUERYCANCEL and PSN_RESET with lParam 0, once each (4, 31, 34, 46).
  That is `DefDlgProc`, which posts it for any dialog, unless its Cancel
  button is disabled (S10, S11, S27, and 32 and 48 for sheets).
- The close box: PSN_QUERYCANCEL and PSN_RESET with lParam 1, without
  WM_CLOSE or WM_COMMAND (30, 40). After PSM_CANCELTOCLOSE it is OK:
  PSN_KILLACTIVE and PSN_APPLY with lParam 1, and PropertySheetA returns
  1 (39, 49). It still cancels if the program disabled Cancel itself (42,
  50). A wizard's close box cancels with lParam 0, also after
  PSM_CANCELTOCLOSE (45, 47). The cases are PSH_WIZARD's; the built-in
  Windows does the same for the Wizard 97 styles, which weren't run.

Activating a disabled window gives it the focus (S1), whatever its window
procedure does with WM_ACTIVATE (S19, S20), which `SetFocus` refuses it
(S4). If it is minimized, no window has the focus then (S22, S23).

WM_CANCELMODE doesn't make `DefWindowProc` forget an Alt or F10 that is
down: its release asks for the menu, whichever window got the message
(S14 to S18), and whichever window gets the release (S25, S26).

## Main and the branch

Main destroyed the sheet first and enabled its parent after that, so
cases 1 to 7 end with no active window. It also disabled the desktop
window (41), and lost the menu in S15 to S18. The branch does what
Windows 98 SE does as each sheet closes. These differences stay:

- Before `PSCB_INITIALIZED` a wizard of the built-in Windows is active
  and has the focus already (5, 6, 28, 29, 35, 36, 45 to 48, 51; #5046).
- The log shows two more, which are fixed since it was made:
  PSM_SETWIZBUTTONS left the focus on the page's control (in the same
  cases), and PSM_SETCURSEL left it on OK (43, 44). Now it goes where
  Windows 98 SE puts it
  ([probe-dialog-default-button](../probe-dialog-default-button/README.md)).
- As a sheet opens, Windows 98 SE gives the focus to the sheet itself for
  a moment, and then to OK (11, 18, 23, 40, 41). The built-in Windows
  gives it to the page's control at once.
- `SetFocus` that activates a window sends it only one WM_SETFOCUS, and
  `SetActiveWindow(NULL)` (S9) leaves no window active: both are in
  [probe-cbt-activate](../probe-cbt-activate/README.md), with the
  WM_WINDOWPOSCHANGING flags of an activation.
- As the parent is activated, Windows 98 SE sends the sheet
  WM_WINDOWPOSCHANGING 0013 and the parent 0003, and no
  WM_WINDOWPOSCHANGED unless another window was above them (20). The
  built-in Windows sends the parent 0013 and WM_WINDOWPOSCHANGED 1813
  (#3848).
- With another program in front, WM_ACTIVATEAPP doesn't come with the
  activation that `SetFocus` makes (57), and a parent in another thread
  isn't activated before the sheet goes (58), as each thread has an input
  queue of its own (#3848).
- The window's style has WS_DISABLED already as `EnableWindow(FALSE)`
  sends WM_CANCELMODE. Windows 98 SE sets it after WM_KILLFOCUS.
- A message box from PSN_WIZFINISH enables the sheet again as it closes,
  since every box of the built-in Windows enables its owner (51; #4945).
- The hook gets HCBT_SETFOCUS at other places as a sheet opens, as a
  button is clicked and as the page destroys the sheet (8), and as a
  window that doesn't pass WM_ACTIVATE on is activated (S21).
- The owner comes to the front after the other program of case 57 has
  ended, with WM_ACTIVATEAPP, WM_NCACTIVATE and WM_ACTIVATE. On Windows
  98 SE it got none of them while the probe looked.
