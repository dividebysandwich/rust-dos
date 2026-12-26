# Moving a minimized window on Windows 98 SE

This probe is for #3248, 3D Ultra Pinball: Thrillride. Before it starts
Notepad with its readme, the game minimizes its window and then moves it
38 pixels down with MoveWindow, as it hides a window's caption and menu
above the screen. On the built-in Windows that put the minimized caption
below the screen, so the game couldn't be restored.

`minmove.c` makes a top-level window with a caption, a system menu and a
minimize box, minimizes it, and then moves it with MoveWindow, keeping its
size: 38 pixels down from where it is, onto the screen at its left 100
pixels above its bottom, and 38 pixels below where the built-in Windows
puts a minimized caption, which is below the screen. Then it moves it with
SetWindowPos (SWP_NOSIZE) to 100,100. After each step it logs to
`C:\MINMOVE.TXT` the window's rectangle, IsIconic, IsWindowVisible and
GetWindowPlacement's minimized point and normal rectangle, and, when the
rectangle's middle is on the screen, whether WindowFromPoint gives the
window there and the screen's pixel against the desktop's colour. Last,
it restores the window and minimizes it again. Its window procedure is
DefWindowProcA, and it doesn't log the messages the window gets, so it
doesn't show what WM_WINDOWPOSCHANGING holds for these moves, and no move
changes the window's size.

`build.cmd` builds `MINMOVE.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04, a clean install with DirectX 6.1)
booted from a copy of its disk image in rust-dos (main f99aa39a6,
`svga_voodoo3`, `pentium_ii`, 64 MB). The program ran from the Start
menu's StartUp folder. Its log is `results-win98se.txt`, with CRLF
turned into LF.

## Results

- Minimized, the window is at 3000,3000, 160 by 24, off the screen,
  where the taskbar's button stands for it, and that is its placement's
  minimized point.
- MoveWindow and SetWindowPos leave it there: 38 pixels down, onto the
  screen near its bottom left, below the screen and to 100,100, the
  rectangle stays 3000,3000. It stays minimized and visible.
- Restored, it comes back to its normal rectangle, and minimized again
  it goes back to 3000,3000.

So Windows 98 SE doesn't move a minimized top-level window. The built-in
Windows, which has no taskbar, shows the minimized caption at the bottom
left of the screen, and with #3250 leaves it there when a program moves
it with MoveWindow or SetWindowPos, as Windows leaves the window where
its button stands for it. SetWindowPos adds SWP_NOMOVE to the program's
flags before WM_WINDOWPOSCHANGING, so the program sees it there.
