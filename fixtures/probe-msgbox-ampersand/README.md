# How a message box sizes a text with an ampersand on Windows 98 SE

`mbamp.c` is a Win32 program that shows two message boxes with
MessageBoxA. Their texts have an ampersand: in the first, the widest
line has "& " in it, as in the message Read, Write & Type! shows when
the display has more than 256 colours, and in the second the ampersands
come before letters. A thread timer
runs in each box's modal loop. It finds the box's text control, logs
its ID, whether it has SS_NOPREFIX, whether its text is the one given,
and its client size, and logs the height DrawTextA gives for the text
in the control's width, with the control's font, with DT_NOPREFIX and
without. Then it ends the box with EndDialog.

`build.cmd` builds `mbamp.exe` with Visual Studio 2019's x86 tools.
`tools/guest_probe.py` ran it on Windows 98 SE in 86Box, with
`C:\MBAMP\MBAMP.EXE` and its log `C:\MBAMP\MBAMP.TXT`:

- `results-win98se-86box.txt`: Windows 98 SE.
- `results-rust-dos-main.txt`: main 83c8abc2c.
- `results-rust-dos-branch.txt`: the change.

What Windows 98 SE does:

- The text control has the ID FFFFh and SS_NOPREFIX, and its text is
  the one given, ampersands included.
- The control is as wide as the widest line with its ampersands drawn,
  and holds the text's height as DrawTextA gives it with DT_NOPREFIX
  (52 pixels for the first text in 261, 26 for the second in 267). It
  is 2 pixels wider and taller than the text (#3702).

On main the box measures the text without DT_NOPREFIX, so an ampersand
before a space or a letter counts for nothing. The control is narrower
(253 for both), the drawn lines wrap once more, and the last line is
cut off. On the branch the control holds the text, 259 x 52 and
265 x 26.
