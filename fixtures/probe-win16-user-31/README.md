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
`C:\PRB\USER31.TXT`. A call that ends the program would end the log, so it
starts a copy of itself for each of its sections, and one for each null
pointer and each pointer with a selector that isn't there. One more copy
only disables the input and ends. The probe calls USER32's keybd_event,
ClipCursor and GetClipCursor through CallProc32W.
It needs `C:\PRB\DIR` with the files `ONE.TXT` and `NOEXT` and the folder
`SUB`, which has a file.

`build.sh` builds it with Open Watcom 2.0 beta (the build of 2026-10-01).

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, this pull request's branch, through the same script:
  `results-rust-dos-branch.txt`. Main lacks the entries the probe gives
  itself input with, and ends the program at its next call of
  EnableHardwareInput.

The two logs differ here:

- The list box's files are in the order of the folder on the disk, which
  isn't the same.
- The 16-bit SetClipboardData is a stub in rust-dos (#4720), so the
  clipboard stays empty and GetPriorityClipboardFormat returns 0. A unit
  test covers its other answers.
- mouse_event leaves 0 in DX on Windows and its argument in rust-dos.
- Relative moves by mouse_event aren't accelerated in rust-dos, and
  SPI_GETMOUSE gives other values (#5281).
- ScrollWindowEx without SW_INVALIDATE, with a child in the window, gives
  another kind of region, and leaves the window with something to paint
  (#5282).
- DlgDirSelectEx of a control that isn't there ends the program on
  Windows. In rust-dos it returns 0 and writes nothing.

## What Windows 98 SE does

- **EnableHardwareInput** returns the value that it was given before, as
  it was given (5 comes back as 5), and 1 at first.
- While it is disabled, a key gives no message, but GetAsyncKeyState
  follows it. The mouse does nothing at all: the cursor stays, and
  GetAsyncKeyState doesn't see a button go down, or up if it was down
  before. SetCursorPos still moves the cursor, with its WM_MOUSEMOVE.
- Nothing that came while it was disabled comes after it is enabled. What
  came just before the call that disables it still comes.
- It stays disabled when the program that disabled it ends.
- **keybd_event** takes the key in AL, with 80h in AH for a release, and
  the scan code in BL. Bit 0 of BH is the message's extended bit. Bit 30
  of the message, whether the key was down, is what GetKeyState has, not
  GetAsyncKeyState: it is clear for the release of a key that is up
  already or that went down while the input was disabled, and set for a
  second release of a key whose first one came while it was. USER32's
  keybd_event gives the same bit.
- **mouse_event** takes USER32's flags in AX: 2 to 40h are the left,
  right and middle button going down and up, 1 a move by BX and CX, and
  8000h with it a move to a place, where 0 to FFFFh is the whole screen.
  A move by more than 2 goes twice as far, with the mouse's settings as
  they are after setup.
- **GetMessageExtraInfo** gives what DI (the high word) and SI had at the
  keybd_event or mouse_event of the last message, also outside a message.
- **LoadMenuIndirect** takes a 16-bit template, with strings of bytes in
  the ANSI code page. Its header's second word is an offset to the first
  item.
- **DlgDirSelectEx** and **DlgDirSelectComboBoxEx** do what DlgDirSelect
  and DlgDirSelectComboBox do, but cut the text to the size given, with
  the NUL. With a size of 0 they write nothing and return the same.
- With nothing selected, both return 0 and write to the buffer, where
  DlgDirSelect and DlgDirSelectComboBox leave it alone. A combo box gives
  an empty string. A list box gives what USER's own buffer held, which
  can be anything, so the log says only "written" there and rust-dos
  gives an empty string. DlgDirSelectComboBoxEx does the same when there
  is no such control.
- **GetClipCursor** gives the low 16 bits of ClipCursor's rectangle as it
  was given, past the screen's edges too. USER32's gives the same, also
  for one with larger numbers.
- The clip then keeps the cursor on the screen first, then past the
  rectangle's left and top, then before its right and bottom. So one off
  the screen takes the cursor there, and one with nothing in it puts the
  cursor a pixel to the left of its right edge and above its bottom.
- **ScrollWindowEx** returns the uncovered region's kind (2 a rectangle,
  3 more than one, 1 none) and writes its box, also when it returns 1. It
  returns 0 for a window that doesn't exist and leaves the box alone.
- **GetPriorityClipboardFormat** returns 0 when the clipboard is empty
  and -1 when it has none of the formats. With CF_TEXT on it, CF_OEMTEXT
  doesn't count, at least while the program has it open.
- A null pointer ends the program in GetClipCursor and LoadMenuIndirect.
  The others return 0, and SPI_GETWORKAREA of SystemParametersInfo 1.
- A pointer with a selector that isn't there ends it in LoadMenuIndirect.
  The others return 0, GetClipCursor and SPI_GETWORKAREA too.
