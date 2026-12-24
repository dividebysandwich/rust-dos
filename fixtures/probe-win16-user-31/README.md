# USER functions that came with Windows 3.1

Crystal Caliburn (#5223) ended on the built-in Windows when a game
started, because its sound library calls EnableHardwareInput, which the
16-bit USER didn't have. This probe records what that function and eight
others that it lacked do on Windows 98 SE: LoadMenuIndirect,
GetOpenClipboardWindow, GetMessageExtraInfo, GetClipCursor,
ScrollWindowEx, GetPriorityClipboardFormat, DlgDirSelectEx and
DlgDirSelectComboBoxEx.

## The program

`user31.c` is a Win16 program. It gives itself input with USER's own
entries for keys and the mouse, ordinals 289 and 299, which take their
arguments in registers, so nobody has to touch the machine. It writes to
`C:\PRB\USER31.TXT` and starts itself once more with an argument: that
copy only disables the input and ends. It needs `C:\PRB\DIR` with the
files `ONE.TXT` and `NOEXT` and the folder `SUB`.

`build.sh` builds it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, this pull request's branch, through the same script:
  `results-rust-dos-branch.txt`. Main lacks the entries the probe gives
  itself input with, and ends the program at its next call of
  EnableHardwareInput.

The two logs differ in two places. The list box's files are in the order
of the folder on the disk, which isn't the same. And the 16-bit
SetClipboardData is a stub in rust-dos (#4720), so the clipboard stays
empty and GetPriorityClipboardFormat returns 0. A unit test covers its
other answers.

## What Windows 98 SE does

- **EnableHardwareInput** returns the value that it was given before, as
  it was given (5 comes back as 5), and 1 at first.
- While it is disabled, a key gives no message, but GetAsyncKeyState
  follows it. The mouse does nothing at all: the cursor stays, and
  GetAsyncKeyState doesn't see a button go down, or up if it was down
  before. SetCursorPos still moves the cursor, with its WM_MOUSEMOVE.
- Nothing that came while it was disabled comes after it is enabled.
- It stays disabled when the program that disabled it ends.
- **LoadMenuIndirect** takes a 16-bit template, with strings of bytes.
- **DlgDirSelectEx** and **DlgDirSelectComboBoxEx** do what DlgDirSelect
  and DlgDirSelectComboBox do, but cut the text to the size given, with
  the NUL. With a size of 0 they write nothing and return the same.
- With nothing selected, both return 0 and write to the buffer, where
  DlgDirSelect and DlgDirSelectComboBox leave it alone. The probe logs
  only "written" then, for the list box and for the combo box, so the
  log doesn't show what they write. rust-dos gives an empty string for
  both.
- **GetClipCursor** gives ClipCursor's rectangle as it was given, past
  the screen's edges too. USER32's gives the same.
- **ScrollWindowEx** returns the uncovered region's kind (2 a rectangle,
  3 more than one, 1 none) and writes its box, also when it returns 1. It
  returns 0 for a window that doesn't exist.
- **GetPriorityClipboardFormat** returns 0 when the clipboard is empty
  and -1 when it has none of the formats.
- **GetMessageExtraInfo** returned 0 here.
