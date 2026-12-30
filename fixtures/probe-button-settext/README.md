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

`BTNTEXT3.EXE` is the same program marked as made for Windows 3.10. Its
log is `results-310-win98se-86box.txt`, without the rows. There the
messages differed in 208 stages before and differ in none after.

`user16.c` is a 16-bit program, marked as made for Windows 3.0, 3.10 and
4.0 in turn (`USER1630.EXE`, `USER1631.EXE`, `USER1640.EXE`). It makes a
`BS_USERBUTTON`, presses it and lets it go, and then paints one button of
each other kind. It logs what the parent is told, and what `DefWindowProc`
answers to `WM_CTLCOLOR`. `results-user16-win98se-86box.txt` has the three
logs. rust-dos's are the same but for the last word of `WM_DRAWITEM`, an
address.

## Results

- Setting the text paints the whole button at once, with the messages of
  one painting: `WM_CTLCOLORBTN` for push buttons and those with
  `BS_PUSHLIKE`, `WM_CTLCOLORSTATIC` for check boxes and radio buttons,
  and `WM_CTLCOLORBTN` and `WM_DRAWITEM` (`ODA_DRAWENTIRE`) for an
  owner-drawn button. Nothing else is cleared, so an owner-drawn button
  keeps what its parent drew there.
- A group box, whose painting leaves its inside alone, first asks for the
  `WM_CTLCOLORSTATIC` brush once more and clears the old label with it. It
  is painted at once, and if it had a label, gets a `WM_PAINT` later.
- A hidden button's parent gets no message.
- A `BS_USERBUTTON` has the style `BS_PUSHBUTTON` once it is made, and
  looks like one, in a program marked 3.10 or 4.0. In one marked 3.0 it
  keeps its style, and its parent gets `BN_PAINT`, `BN_HILITE` and
  `BN_UNHILITE`.
- In a program marked 3.10 or 3.0, the parent gets `WM_CTLCOLORBTN` for
  every kind of button, where one marked 4.0 gets `WM_CTLCOLORSTATIC`. A
  16-bit program sees the same as `CTLCOLOR_BTN` and `CTLCOLOR_STATIC`.
- A label longer than its group box isn't clipped to the box when it is
  cleared: 134x18 pixels of the parent beside the box get the brush too,
  and the `WM_PAINT` after leaves them so. rust-dos clears 132x17: its
  place for a label is a pixel or two smaller (#5710).
- A `BS_PUSHBOX` is filled with the `WM_CTLCOLORSTATIC` brush and shows
  its label, at the left and in the middle of its height, without a box.

The log also has where the labels are for each alignment, which
rust-dos places a pixel or two differently (#5710).
