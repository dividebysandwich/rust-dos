# A message box over a full-screen DirectDraw picture

Fur Fighters, without its SAVE folder, calls MessageBoxA with no owner
from DirectDraw's exclusive full-screen mode, and the box can't be seen:
the game seems to hang until a key ends it. This probe asks Windows 98 SE
whether it shows such a box. It doesn't, and rust-dos does the same.

`fsbox.c` takes exclusive full-screen mode at 640x480 and 16 bits, with a
primary surface and one back buffer, and fills the front red and the back
blue. It opens a message box for each case below, before a flip, after one
and after FlipToGDISurface. While the box is open, a timer writes the
box's styles and owner, the foreground window, the first four visible
windows from the front, and the color at one place inside the box: from
GetPixel on the screen, and from Lock on each surface. It writes
`C:\FSBOX.TXT`, which ends with `done`. `build.sh` builds it with
OpenWatcom.

Two runs of `tools/guest_probe.py`, 2026-12-23, in 86Box 6.0:

- `results-win98se-s3-86box.txt`: the standard machine, an S3 ViRGE, with
  DirectX 6.1.
- `results-win98se-dx9c-v3-86box.txt`: a Voodoo3 3000 PCI with 3dfx's
  driver, and DirectX 9.0c.

## Results

| Box | In front of the program's window | On the screen |
|---|---|---|
| no owner (with MB_ICONHAND, and with MB_SETFOREGROUND or MB_TASKMODAL too) | no: it is second | no |
| no owner, MB_TOPMOST or MB_SYSTEMMODAL | yes | only while GDI's surface is the front |
| owned by the program's window | yes | only while GDI's surface is the front |

- DirectDraw has made the program's window topmost. A box with no owner
  isn't, so it opens behind that window, which covers the screen. It is
  the foreground window all the same, and a key closes it.
- Windows doesn't flip to GDI's surface for a box. After an odd number of
  flips that surface is the back buffer, and a box in front of the window
  is drawn there, where nobody sees it, until the program flips again or
  calls FlipToGDISurface.
- After an MB_TASKMODAL box with no owner, another program's window is in
  the foreground and the surfaces are lost.
- The Voodoo3's MB_TOPMOST line has the box while it isn't visible yet:
  the timer came too soon. The ViRGE's has it in front.

rust-dos's built-in Windows, on its S3 card, has the same order of windows,
foreground window, GDI surface and lost surfaces in each case. The
box's style bits and the exact shades differ.
