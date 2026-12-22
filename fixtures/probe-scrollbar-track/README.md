# A scroll bar's track on Windows 98 SE

This probe was for #3106. On the built-in Windows, the tracks of scroll
bars were plain light gray, as Star Wars: Yoda Stories shows in its
inventory and in its Game Speed dialog. The probe asks Windows 98 SE how
it paints them.

`sbprb.c` logs to `C:\YODAPRB\SBPRB.TXT` the system colors that matter,
what GetObject gives for GetSysColorBrush(COLOR_SCROLLBAR) and for the
brush DefWindowProcA answers WM_CTLCOLORSCROLLBAR with, for a SCROLLBAR
control and for a window, and the DC's colors after it. Then it reads
from the screen eight pixels in a row and eight in a column of the track
of a window's own vertical scroll bar and of a horizontal SCROLLBAR
control in it.

`build.cmd` builds `SBPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image, with the standard colors. The program ran from the `run=`
line of `WIN.INI`. Its log is `results-win98se-86box.txt`, with CRLF
turned into LF.

The same program ran on the built-in Windows 98 SE (`builtin_windows=true`,
`windows_version=98se`) of rust-dos at 0795c1a01 (main at 2811b3c1e with
#3040, #3046 and #3052 merged in, none of which touches scroll bars),
from `C:\YODAPRB`.

## Results

- **WM_CTLCOLORSCROLLBAR** sets the DC's text color to COLOR_3DFACE
  (C0C0C0) and its background to COLOR_3DHILIGHT (FFFFFF), and answers
  with a pattern brush (lbStyle 3, BS_PATTERN), the same handle for the
  control and the window. GetSysColorBrush(COLOR_SCROLLBAR) is a solid
  brush of C0C0C0.
- **The tracks** are a checkerboard of FFFFFF and C0C0C0 pixels, for
  the window's scroll bar and for the control.

The built-in Windows set the same DC colors, but answered with the
solid COLOR_SCROLLBAR brush, so both tracks were C0C0C0 all over.

With this change (0377b0ec3: main 174f08ca2, which has #3040, with
#3046, #3052, #3104 and #3107 at 70fed4798 merged in), the built-in
Windows answers with a pattern brush, the same one for the control and
the window, and reads the same pixels as Windows 98 SE from both
tracks. GetObject's lbHatch is 0 where Windows 98 SE gives a bitmap
handle (#3109).
