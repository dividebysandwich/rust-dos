# A minimized window's caption on Windows 98 SE

This probe was for #3102, Star Wars: Yoda Stories, whose Window, Hide
Me! minimizes the game's window. On the built-in Windows the window then
shows as a caption bar at the bottom left of the screen, and neither its
restore button nor a double click on its caption brings it back. The
probe asks Windows 98 SE what WM_NCHITTEST gives across the caption of
a minimized window, and what a double click on it does.

`minprb.c` makes a top-level window with a caption, a system menu and a
minimize box, and no maximize box, as the game's window has. It logs to
`C:\YODAPRB\MINPRB.TXT` the hit test codes across its caption, at five
points and then at every second pixel from 64 in from its right edge,
as letters (the code plus 'A': C caption, D system menu, I minimize, J
maximize, U close, S border), first as it is and then minimized. Then
it sends DefWindowProcA a WM_NCLBUTTONDBLCLK with HTCAPTION, and one
with HTCLIENT, each to the minimized window, and logs whether it is
still minimized. Last, it does the same hit tests for an MDI child with
every box, in a frame window.

`build.cmd` builds `MINPRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on an ax6bc board
with a Pentium II at 350 MHz and 128 MB, from a copy of an installed
disk image. The program ran from the `run=` line of `WIN.INI`. Its log
is `results-win98se-86box.txt`, with CRLF turned into LF.

The same program ran on the built-in Windows 98 SE (`builtin_windows=true`,
`windows_version=98se`) of rust-dos at 0795c1a01 (main at 2811b3c1e with
#3040, #3046 and #3052 merged in, none of which touches the hit test or
DefWindowProc's clicks), from `C:\YODAPRB`.

## Results

- **A minimized window** is hit-tested as its caption with its
  buttons: the system menu at the left, then the caption, then the
  minimize (here a restore), maximize and close buttons, 18 pixels
  each, ending 4 pixels in from the right edge, whatever the window's
  frame. The last 4 pixels are the caption. A top-level window and an
  MDI child give the same codes.
- **A double click on its caption** restores it, though it has no
  maximize box. One sent as HTCLIENT leaves it minimized.
- Windows 98 SE moved the minimized top-level window to 3000,3000, off
  the screen, as its taskbar shows it. The built-in Windows, which has
  no taskbar, puts it at the bottom left.

The built-in Windows gave HTCAPTION for every point of a minimized
window, so its restore button couldn't be clicked, and it restored the
window from an HTCLIENT double click and not from a caption one, as the
window has no maximize box.

With this change (0377b0ec3: main 174f08ca2, which has #3040, with
#3046, #3052, #3104 at 33cc97278 and #3107 merged in), the built-in
Windows gives every hit test code and both double clicks' results that
Windows 98 SE gives. Only the minimized windows' places differ: the
built-in Windows puts the top-level one at the bottom left of the
screen, as it has no taskbar, and the MDI child's icon at another
height.
