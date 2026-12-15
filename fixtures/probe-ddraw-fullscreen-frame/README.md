# A captionless window taken full screen by DirectDraw, Windows 98 SE

This probe is for Buckmasters Deer Hunting (2000). Its window starts at
640x480 with a caption, as style 04CA0121 with WS_EX_CLIENTEDGE. The
game then sets the style to 14000120 with SetWindowLong, with no
SetWindowPos and SWP_FRAMECHANGED after it, and calls DirectDraw's
SetCooperativeLevel(DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN) and
SetDisplayMode(640, 480, 16). On rust-dos's default 640x480 desktop the
window kept the frame of its caption: its client area started at 5,24
on the screen, so each click reached the game 24 pixels above and 5 to
the left of the pointer, and Quick-Hunt and the hunter screen's buttons
didn't respond. On an 800x600 desktop the clicks were right. The probe
asks Windows 98 SE what it does with the same calls.

`ddframe.c` does the game's sequence twice: first with the desktop set
to 640x480 by ChangeDisplaySettings, then at 800x600. Each time it makes
the window with the game's styles and no size, moves it to 0,0 at
640x480, shows it and makes it the foreground window, clears the caption
with SetWindowLong, and calls DirectDrawCreate, SetCooperativeLevel,
SetDisplayMode and Release. After each step it logs to
`C:\DDFRAME\DDFRAME.TXT` the window rectangle, the client rectangle, the
client area's origin on the screen (ClientToScreen of 0,0), the style
and the screen's size, and between them the window's WM_NCCALCSIZE
(with its rectangle before and after DefWindowProc),
WM_WINDOWPOSCHANGING and WM_WINDOWPOSCHANGED (with their flags),
WM_SIZE, WM_MOVE, WM_STYLECHANGING, WM_STYLECHANGED and
WM_DISPLAYCHANGE. It loads `ddraw.dll` at run time.

`build.cmd` builds `DDFRAME.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) with DirectX 8.0a ran in 86Box 6.0
on the standard machine of [guest-probes.md](../../docs/guest-probes.md)
(an S3 ViRGE, at 640x480 in 8 bits at the start), from a copy of an
installed disk image. The program ran from the `run=` line of
`WIN.INI` and was the foreground window. Its log is
`results-win98se-86box.txt`, and that of rust-dos main d9a4b5337 on the
same files is `results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-ddframe -- \
    python tools/guest_probe.py --kind windows --image w98se-dx8a.img \
    --put fixtures/probe-ddraw-fullscreen-frame/ddframe.exe='C:\DDFRAME\DDFRAME.EXE' \
    --run 'C:\DDFRAME\DDFRAME.EXE' --log 'C:\DDFRAME\DDFRAME.TXT' --done done \
    --out fixtures/probe-ddraw-fullscreen-frame/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-ddraw-fullscreen-frame/results-rust-dos.txt
```

## What it shows

At a 640x480 desktop Windows 98 SE keeps the old frame. SetWindowLong
sends WM_STYLECHANGING and WM_STYLECHANGED and nothing else.
SetCooperativeLevel and SetDisplayMode each call SetWindowPos for 0,0
at 640x480 with flags 0014 (SWP_NOZORDER | SWP_NOACTIVATE) and then
with flags 0013. The size doesn't change, so no WM_NCCALCSIZE comes.
The client area stays at 630x451 with its origin at 5,24 through
Release.

At an 800x600 desktop SetCooperativeLevel resizes the window to the
screen. That sends WM_NCCALCSIZE, which DefWindowProc answers from the
new style: only WS_EX_CLIENTEDGE's 2-pixel edge is left. SetDisplayMode
then resizes it to 640x480 the same way, with the client origin at 2,2.

rust-dos has the same rectangles as Windows at every step from
MoveWindow on, at both desktop sizes, so the offset at 640x480 is the
game's own behaviour on that desktop. The logs also differ in details
that Buckmasters doesn't depend on, and none of them changes a
rectangle after MoveWindow:

- the frame WM_NCCALCSIZE gives a window made with no size: 3,22 on
  Windows and 5,24 on rust-dos, so the client rectangles differ until
  MoveWindow (106x2 at 3,22 against 102x0 at 5,24);
- the flags WM_WINDOWPOSCHANGING carries: rust-dos adds SWP_NOMOVE
  where the position doesn't change and SWP_NOSIZE where the size
  doesn't, so MoveWindow's is 001E against Windows' 001C, and the
  first SetWindowPos of each pair DirectDraw makes is 0017 against
  0014 at 640x480 and 0016 against 0014 at 800x600;
- the flags WM_WINDOWPOSCHANGED carries: 101E against Windows' 001E for
  MoveWindow, 1847 against 1843 for ShowWindow;
- ShowWindow and SetForegroundWindow: Windows sends two
  WM_WINDOWPOSCHANGING, both with a size of 0x0, with flags 0043 and
  then 0003, and rust-dos one, with 640x480 and 0043;
- the WM_MOVE that MoveWindow sends on Windows, where the client area
  moves from 3,22 to 5,24 (both send one for ShowWindow);
- at 640x480, the pair of SetWindowPos calls that SetDisplayMode makes
  on Windows, flags 0014 and 0013: rust-dos's SetDisplayMode makes none
  there;
- the desktop's depth (8 bits on this machine, 32 on rust-dos), and the
  mode Release goes back to: 640x480 in 8 bits after both runs on
  Windows, the desktop the probe set on rust-dos.
