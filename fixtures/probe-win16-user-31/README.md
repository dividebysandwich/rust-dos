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
copy only disables the input and ends. A null pointer may end the
program that passes it, so six more copies pass one to a function each.
It needs `C:\PRB\DIR` with the files `ONE.TXT` and `NOEXT` and the folder
`SUB`.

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
- **keybd_event** takes the key in AL, with 80h in AH for a release, and
  the scan code in BL. Bit 0 of BH is the message's extended bit. The
  message of a release of a key that is up already says so: its bit 30,
  the key's state before, is clear.
- **mouse_event** takes USER32's flags in AX: 2 to 40h are the left,
  right and middle button going down and up, 1 a move by BX and CX, and
  8000h with it a move to a place, where 0 to FFFFh is the whole screen.
- **LoadMenuIndirect** takes a 16-bit template, with strings of bytes.
- **DlgDirSelectEx** and **DlgDirSelectComboBoxEx** do what DlgDirSelect
  and DlgDirSelectComboBox do, but cut the text to the size given, with
  the NUL. With a size of 0 they write nothing and return the same.
- With nothing selected, both return 0 and write to the buffer, where
  DlgDirSelect and DlgDirSelectComboBox leave it alone. A combo box gives
  an empty string. A list box gives what USER's own buffer held, which
  can be anything, so the log says only "written" there and rust-dos
  gives an empty string.
- **GetClipCursor** gives ClipCursor's rectangle as it was given, past
  the screen's edges too. USER32's gives the same.
- **ScrollWindowEx** returns the uncovered region's kind (2 a rectangle,
  3 more than one, 1 none) and writes its box, also when it returns 1. It
  returns 0 for a window that doesn't exist.
- **GetPriorityClipboardFormat** returns 0 when the clipboard is empty
  and -1 when it has none of the formats.
- **GetMessageExtraInfo** returned 0 here.
- A null pointer ends the program in GetClipCursor and LoadMenuIndirect.
  The others return: 0, and SPI_GETWORKAREA of SystemParametersInfo 1.
