# DirectDraw's exclusive mode when another program takes the activation

This probe is for #3220. In a mission, Outpost 2's Online Manual (and
F1 in its tutorials) calls WinHelpA, whose window opened behind the
game's DirectDraw picture on the built-in Windows. The probe asks
Windows 98 SE what DirectDraw's exclusive full-screen mode does when
another program's window becomes the active one, and when the
program's window is active again.

`ddact.c` makes a full-screen popup window and a second full-screen
popup that the first owns and a smaller popup that the second owns, as
Outpost 2's game and main menu are, takes exclusive mode on the first
with IDirectDraw (`DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN`), sets 800x600 at
16 bits, a size the desktop (640x480 at 8 bits) doesn't have, and makes
a primary surface with a back buffer, an off-screen surface in video
memory and one in system memory. Then it starts Notepad and waits for it
to be the foreground window, closes it, restores its own window with
ShowWindow(SW_RESTORE) and calls SetForegroundWindow, and at last sets
DDSCL_NORMAL. Its window procedure logs every message it gets, in order,
with the screen's size when it comes; the owned popups' procedure logs
WM_SHOWWINDOW and WM_WINDOWPOSCHANGED. At each step the program logs
whether its window is the foreground, active, minimized, visible and
topmost one, its rectangle, whether each owned popup is visible, the
screen's size and depth, GetDisplayMode, and what IsLost and Lock return
for each surface, and it logs what a color fill, a Blt and a Flip
return, and what Restore returns, while Notepad is in front and after.
After the last Restore it takes its messages for 15 seconds, so that the
screen can be looked at. It writes `C:\DDACT.TXT` and quits.

`DDACT.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 (build 9001) on an
ax6bc board with a Pentium II at 350 MHz, 128 MB and a Voodoo3 3000 PCI
with 3dfx's driver, from a copy of an installed disk image, with the
desktop at 640x480 and 256 colors. The program ran from the Start menu's
Run. Its log is `results-win98se-86box.txt`, with CRLF turned into LF.
Four earlier runs, with fewer popups, gave the same messages for the
window in the same order.

## Results

- **Another program's window takes the activation.** The program's
  window gets WM_NCACTIVATE and WM_ACTIVATE with WA_INACTIVE. Then,
  before its procedure gets WM_ACTIVATEAPP with wParam FALSE, the
  display goes back to the desktop's mode: the window is resized to
  the desktop's size (WM_SIZE 640x480) and gets WM_DISPLAYCHANGE (8
  bits, 640x480). Then the window is minimized without being activated
  (flags 8170: SWP_SHOWWINDOW, SWP_NOACTIVATE), to 3000,3000, and
  stays topmost. Before it moves, each owned popup gets WM_SHOWWINDOW
  with wParam FALSE and lParam SW_PARENTCLOSING (1), and DefWindowProc
  hides it: a second WM_SHOWWINDOW (FALSE, 0) comes, from ShowWindow.
  The popup that the owned popup owns gets them first, then the owned
  popup. Only then does WM_ACTIVATEAPP (FALSE) come.
- **While another program is in front**, the primary, its back buffer
  and the off-screen surface in video memory are lost: IsLost, Lock, a
  color fill, Blt and Flip return DDERR_SURFACELOST (887601C2), and
  Restore returns DDERR_WRONGMODE (8876024B). The surface in system
  memory isn't lost. GetDisplayMode still gives 800x600 at 16 bits.
- **Notepad closes.** Windows activates the minimized window: it gets
  WM_NCACTIVATE and WM_ACTIVATE, both with the minimized flag, and no
  WM_ACTIVATEAPP.
- **The window is restored** (ShowWindow SW_RESTORE). It gets back its
  last rectangle (640x480) and WM_SIZE. After the WM_SIZE, each owned
  popup gets WM_SHOWWINDOW with wParam TRUE and lParam
  SW_PARENTOPENING (3), then a second (TRUE, 0), in the same order,
  and both are visible again. Then the window gets WM_ACTIVATE, and
  afterwards, as posted messages come, DirectDraw makes it cover the
  screen (SWP_NOZORDER, SWP_NOACTIVATE) and topmost (SWP_NOMOVE,
  SWP_NOSIZE, SWP_NOACTIVATE), and then its procedure gets
  WM_ACTIVATEAPP with wParam TRUE.
- **The mode stays the desktop's** in this run, unlike in the five
  below. No WM_DISPLAYCHANGE comes, the
  screen stays 640x480 at 8 bits (86Box's window showed the desktop
  with the probe's 16-bit fill across it as stripes), and the surfaces
  are still lost. Restore now succeeds for each, and so do the fill,
  Blt and Flip: the program has to set its mode again itself.
- **DDSCL_NORMAL** takes the window out of the topmost ones.

## The run on an S3 ViRGE

The same `DDACT.EXE`, built from this folder's source, ran unchanged
for #4204 on the standard machine of `tools/guest_probe.py` (an AX6BC
board, a Pentium II at 350 MHz, 128 MB, an S3 ViRGE with Windows 98
SE's own driver, DirectX 6.1, the desktop at 640x480 and 256 colors):

    python tools/guest_probe.py --kind windows --image IMAGE \
        --put DDACT.EXE='C:\DDACT.EXE' --run 'C:\DDACT.EXE' \
        --log 'C:\DDACT.TXT' --done done \
        --out results-win98se-s3-86box.txt

Its log is `results-win98se-s3-86box.txt`. Windows 98's Welcome window,
which a first start opens and this probe doesn't close, took the
activation before Notepad did, so the window was already minimized
when Notepad started, and Notepad's closing gave the activation to the
Welcome window and not to the probe's. While the window was away,
GetDisplayMode gave the desktop's 640x480 at 8 bits, where the
Voodoo3's gave the program's mode. After ShowWindow(SW_RESTORE) and
SetForegroundWindow the S3's DirectDraw set the program's mode again:
the window covered 800x600 and got WM_DISPLAYCHANGE (16 bits, 800x600)
before WM_ACTIVATEAPP (TRUE), and the screen and GetDisplayMode gave
800x600 at 16 bits.

## The runs on a Trio64 and with three setups of a Voodoo3

The same `DDACT.EXE` ran the same way on four more images of Windows 98
SE, with `--set Video.gfxcard=s3_trio64_pci` or `voodoo3_3k_pci`:

| Log | Driver | DirectX |
|---|---|---|
| `results-win98se-trio64-86box.txt` | Windows 98 SE's own | 6.1 |
| `results-win98se-v3-1151-dx61-86box.txt` | 3dfx's 4.11.01.1151 | 6.1 |
| `results-win98se-v3-1151-dx8a-86box.txt` | 3dfx's 4.11.01.1151 | 8.0a |
| `results-win98se-v3-666-dx7-86box.txt` | 3dfx's 4.12.01.0666 | 7 |

All four did what the ViRGE's did. While the window was away,
GetDisplayMode gave the desktop's mode. After the window was restored,
it was made to cover 800x600, then topmost if it wasn't, and then the
windows got WM_DISPLAYCHANGE (16 bits, 800x600). WM_ACTIVATEAPP (TRUE)
came after that. The surfaces were lost until Restore.

On the Voodoo3 Notepad's closing gave the activation to the minimized
window, as in the first run. So neither the card, these
drivers nor the order of the activations explains why the desktop's mode
stayed in the first run. The DirectX and driver versions of its image
weren't written down. The built-in Windows does what the other five runs
show (#4204).

## What the program does besides

Built under another name the program does one more thing, by the letter
after `DDACT`. These ran on the Voodoo3 with DirectX 6.1:

- **`DDACTN.EXE`** sets the level with DDSCL_NOWINDOWCHANGES
  (`results-win98se-v3-nowindowchanges-86box.txt`). Its window isn't
  minimized, and nothing resizes it. The desktop's mode comes with
  WM_DISPLAYCHANGE all the same, before WM_ACTIVATEAPP (FALSE), and as
  Notepad closes the program's mode does, before WM_ACTIVATEAPP (TRUE).
- **`DDACTM.EXE`** calls RestoreDisplayMode while Notepad is in front
  (`results-win98se-v3-restoredisplaymode-86box.txt`). It returns DD_OK,
  and the program's mode comes back with the window as without it.
- **`DDACTP.EXE`** releases its primary surface then
  (`results-win98se-v3-primary-released-86box.txt`). The mode that
  SetDisplayMode set comes back here too.
