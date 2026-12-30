# What a button does when its text is set, on Windows 98 SE

This probe was written for #4656: in MechCommander 2's setup, a click on
an install type put a gray box over each of the three pictures. The setup
sets the text of its owner-drawn buttons, and rust-dos cleared the place
of the old label with the brush for `WM_CTLCOLORSTATIC`, whatever kind of
button it was.

`btntext.c` makes each kind of button in a window of its own, paints its
client area green and sets its text. It logs the messages that the button
(`b`) and its parent (`p`) get meanwhile, the box around what isn't green
any more, and how many pixels have the brush for `WM_CTLCOLORSTATIC`
(red), the one for `WM_CTLCOLORBTN` (blue) or neither. It does the same
for the `WM_PAINT` that may follow, for a repaint, for `WM_SETFOCUS` and
for a longer text on the focused button.

## The run

```
sh build.sh                  # MinGW-w64
WATCOM=... sh build16.sh     # Open Watcom
python tools/guest_probe.py --kind windows --image w98se.img \
    --put BTNTEXT.EXE='C:\PRB\BTNTEXT.EXE' --run 'C:\PRB\BTNTEXT.EXE' \
    --log 'C:\PRB\BTNTEXT.TXT' --done done
```

`results-win98se-86box.txt` is from Windows 98 SE in 86Box 6.0, on the
machine of `tools/guest_probe.py`. The lists of rows are left in it only
for the group boxes. `results-rust-dos-main.txt` and
`results-rust-dos-branch.txt` are rust-dos's, before and after the change:
of the 315 stages, the messages differed from Windows' in 133 before and
differ in none after it.

`btncases.c` (`BTNCASES.EXE`) has what the first program leaves out: a text
that doesn't change, an empty and a NULL one, a hidden parent, labels
longer than the button with a check box beside it, `WS_CLIPSIBLINGS` and
`WS_CLIPCHILDREN`, fonts, images, `BS_USERBUTTON` and `BS_PUSHBOX` with
other style bits, pressed, disabled and focused, and buttons made with
another instance: USER32's, none, and those of two DLLs (`btndll.c`),
marked for 3.10 and 4.0. It logs the messages with the height of the font
in the DC, the update rectangles, the pixels in the button and outside it,
and the boxes around what was drawn and around the label. It wants both
DLLs in `C:\PRB` (`--put`).

`build.sh` marks both programs as made for older versions too, by their
subsystem version: `BTNTEXT3.EXE` for 3.10, and `BTNCAS30.EXE`,
`BTNCAS31.EXE` and `BTNCAS35.EXE` for 3.0, 3.10 and 3.51.

`user16.c` is a 16-bit program, marked as made for Windows 3.0, 3.10 and
4.0 in turn (`USER1630.EXE`, `USER1631.EXE`, `USER1640.EXE`). It makes a
`BS_USERBUTTON`, presses it and lets it go, sets its text, gives it the
focus and takes it away, and then paints one button of each other kind. It
logs what the parent is told, and what `DefWindowProc` answers to
`WM_CTLCOLOR`.

| Program | Windows 98 SE | rust-dos |
|---|---|---|
| `BTNTEXT.EXE` | `results-win98se-86box.txt` | `results-rust-dos-main.txt`, `results-rust-dos-branch.txt` |
| `BTNTEXT3.EXE` | `results-310-win98se-86box.txt` | |
| `BTNCASES.EXE` | `results-cases-win98se-86box.txt` | `results-cases-rust-dos-branch.txt` |
| `BTNCAS31.EXE` | `results-cases-310-win98se-86box.txt` | |
| `BTNCAS30.EXE` | `results-cases-300-win98se-86box.txt` | `results-cases-300-rust-dos-branch.txt` |
| `USER16*.EXE` | `results-user16-win98se-86box.txt` | `results-user16-rust-dos-main.txt` |

The messages of `BTNTEXT.EXE` and `BTNTEXT3.EXE` differed from Windows' in
133 and 208 of 315 stages before the change. After it, no message and no
style of any of these programs differs, but for the style in the note on
3.0 below. Where rust-dos's log would only repeat Windows' messages, it
isn't kept. `BTNCAS35.EXE` was run on both too, with the messages and styles
of `BTNCAS31.EXE`.

## Results

- Setting the text paints the whole button at once, with the messages of
  one painting: `WM_CTLCOLORBTN` for push buttons and those with
  `BS_PUSHLIKE`, `WM_CTLCOLORSTATIC` for check boxes and radio buttons,
  and `WM_CTLCOLORBTN` and `WM_DRAWITEM` (`ODA_DRAWENTIRE`) for an
  owner-drawn button. It does so for the text that the button has already,
  too. Nothing else is cleared, so an owner-drawn button keeps what its
  parent drew there.
- A group box, whose painting leaves its inside alone, first asks for the
  brush once more and clears the old label with it, by the size of its text
  even if it shows an image. It is painted at once, and the place of the
  old label is invalidated, so that a `WM_PAINT` follows if it had one.
- That place isn't clipped to the box: 134x18 pixels of the parent get the
  brush beside a label of 217 pixels, and a check box there is painted
  over. Neither is invalidated. With `WS_CLIPSIBLINGS` nothing outside the
  box is cleared. The new label isn't clipped either.
- A group box with an icon or a bitmap clears the place of its text too, and
  draws the image over it.
- A group box paints nothing when it is pressed or gets the focus.
- A button whose parent is hidden sends no message when its text is set, or
  when it is pressed, let go, disabled or enabled. A hidden button sends
  none when its text is set.
- The parent is asked for the colors with the DC's default font. The
  button's own font is selected after that, also over one that the parent
  selected. `WM_DRAWITEM` comes with the button's font.
- A `BS_USERBUTTON` has the style `BS_PUSHBUTTON` once it is made, and
  looks like one, if its instance's module is marked 3.10 or later. With
  `BS_ICON` or `BS_BITMAP` that takes 4.0. Else it keeps its style: Windows
  paints the background of the whole and the focus rectangle, also with an
  image, and the parent gets `BN_PAINT`, `BN_HILITE` and `BN_UNHILITE`.
  `BN_DISABLE` follows each `BN_PAINT` of a disabled one. With
  `BS_PUSHLIKE` the background isn't filled, and the focus rectangle is a
  push button's.
- The parent gets `WM_CTLCOLORBTN` for every kind of button whose
  instance's module is marked for a version before 4.0, and a 16-bit
  program `CTLCOLOR_BTN` in the same way. A button made with USER32's
  instance or a 4.0 DLL's in a program marked 3.10 is one of version 4.0,
  one made with a 3.10 DLL's instance in a 4.0 program is one of 3.10, and
  one made with no instance has the program's version.
- A `BS_PUSHBOX` is filled with the brush and shows its label, at the left
  and in the middle of its height, without a box. With `BS_PUSHLIKE` it
  isn't filled, the label is in the middle and the focus rectangle is a
  push button's. Pressed and let go, it is drawn as a push button, with the
  label where it was.

## What still differs

- rust-dos's place for a label is a pixel or two off, and an image of a
  group box is up to seven pixels lower. A push button's focus rectangle
  is a pixel larger. The boxes, the pixel counts and the update rectangles
  show it (#5710).
- On Windows a `WM_PAINT` draws a group box's long label beside the box
  too. rust-dos clips it there (#5710).
- Windows draws the image of a disabled button embossed. rust-dos draws it
  as it is (#5710).
- A focus rectangle over the blue brush counts as yellow in rust-dos and as
  "other" on Windows, where blue inverted isn't exactly the yellow brush's
  color.
- The icon is Windows' own, with other pixels than rust-dos's.
- In a program marked 3.0, `CreateWindowEx` drops `WS_CLIPSIBLINGS`, and
  nothing outside the box is cleared with `WS_CLIPCHILDREN` of the parent.
  There are no 32-bit programs for 3.0, and this wasn't looked into.
