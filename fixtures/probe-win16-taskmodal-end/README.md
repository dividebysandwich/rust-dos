# How a task-modal message box hands activation back

This probe is for the end of `MessageBox(NULL, ..., MB_TASKMODAL)` in
`src/win32/user32/dialog.rs` (EndDialog, #3782): when the windows the
box disabled are enabled again, and which window is active as the box
hides.

## The program

`tmbox.c`, built as a Win16 and as a Win32 program, waits 30 s (a
Windows that is still starting takes the activation), shows a
top-level window W and makes it active, then calls `MessageBox(NULL,
..., MB_TASKMODAL | MB_OK)`. A timer finds the box and ends it with
`EndDialog(box, IDOK)`, or, built with `-DWAIT`, leaves it for Enter
pressed by hand. W's window procedure writes each WM_ACTIVATEAPP,
WM_ACTIVATE, WM_NCACTIVATE and WM_ENABLE it gets while the box is up
or ending. Each line has the message's wParam and lParam, whether W is
enabled, whether the box is still a window and visible, and the active
window. After MessageBox returns it writes the state again. It writes
to `C:\TMBOX.TXT`.

Built with Open Watcom C 2.0 beta (December 2026):

    wcl -bt=windows -l=windows -zW tmbox.c
    wcl386 -bt=nt -l=nt_win tmbox.c -fe=tmbox32.exe

`results-wfw311-86box.txt`, `results-rust-dos-main.txt` and
`results-rust-dos-branch.txt` come from an earlier version, without
the wait, whose timer posted the box `WM_COMMAND` IDOK with lParam 0;
on Windows for Workgroups 3.11 OK was then clicked with the mouse.
A post of that command, or of the one the OK button sends (BN_CLICKED
with the button's handle), didn't end the box in these runs on Windows
for Workgroups 3.11 or on Windows 98, which wasn't looked into;
rust-dos ends it.

## Where it ran

- **Windows for Workgroups 3.11** (German) on 86Box 6.0: a Lucky Star
  LS-486E with a 486DX2-66 and a Diamond Stealth64 at 800x600 in 256
  colours, enhanced mode, started from a floppy's GO.BAT. OK clicked:
  `results-wfw311-86box.txt`; EndDialog:
  `results-wfw311-enddialog-86box.txt`.
- **Windows 98 SE** on 86Box (`tools/guest_probe.py`, a clean
  install). Enter pressed on the box: `results-win98se-enter-86box.txt`
  (Win16) and `results-win32-win98se-enter-86box.txt` (Win32);
  EndDialog: `results-win98se-enddialog-86box.txt` and
  `results-win32-win98se-enddialog-86box.txt`.
- **rust-dos** main (build of 6b5e1d704), built-in Windows
  (`builtin_windows=true`, `windows_version=98se`), the program dropped on
  the window: `results-rust-dos-main.txt`.
- **rust-dos** with this change, the same way:
  `results-rust-dos-branch.txt`.

## What it found

When OK is clicked or Enter pressed, W is enabled again (WM_ENABLE
TRUE) while the box is still visible, and W is activated as the box
hides (WM_NCACTIVATE and WM_ACTIVATE TRUE with the box hidden but still
a window), on Windows for Workgroups 3.11 and on Windows 98, for a
Win16 and a Win32 program. The task never loses activation: no
WM_ACTIVATEAPP FALSE.

When the program ends the box with EndDialog itself, nothing enables
W: the box hides with W disabled, the task loses activation
(WM_ACTIVATEAPP FALSE), and W is still disabled after MessageBox
returns, on all three.

On main, W was enabled only after the box was destroyed, whichever way
the box ended: the box hid with W still disabled, so the task lost
activation (WM_ACTIVATEAPP FALSE) and got it back once W was enabled
(WM_ACTIVATEAPP TRUE). The Vampire's Coffin makes a cover window when
it loses activation and destroys it when it gets it back, which nested
until its stack ran out (#3782).

With this change rust-dos gives the same messages in the same order for OK,
and leaves W disabled after the program's own EndDialog (the test
`a_task_modal_message_box_the_program_ends_leaves_its_windows_disabled` in
tests/win32/win32_tests.rs, a Win32 program; this probe wasn't run in
rust-dos for it). Two things still differ as W is activated again. Its
WM_NCACTIVATE and WM_ACTIVATE name the window deactivated, the box
(`00000408`), where all three systems give 0. Windows 98 also sends W
WM_ACTIVATEAPP TRUE first, without a FALSE before it; Windows for Workgroups
3.11 doesn't, and neither does rust-dos. rust-dos's ActivateOtherWindow does
this whenever hiding the active window activates another, so it is left to
its own issue, #3870.
