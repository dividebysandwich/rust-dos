# A message box over a full-screen DirectDraw picture

Fur Fighters, without its SAVE folder, calls MessageBoxA with no owner
from DirectDraw's exclusive full-screen mode, and the box can't be seen:
the game seems to hang until a key ends it. This probe asks Windows 98 SE
whether it shows such a box. It doesn't, and rust-dos does the same.

`fsbox.c` takes exclusive full-screen mode at 640x480 and 16 bits, with a
primary surface and one back buffer. For each case it puts GDI's surface
in front, fills the front red and the back blue, flips once or not at
all, and opens a message box. Once the box is visible, a timer writes its
styles and owner, the foreground window, the first four visible windows
from the front, and the color at one place inside the box. "front
surface" and "back" are the pixels that Lock gives, or its error, and the
front is what the screen shows. GetPixel reads GDI's surface, which can
be the back buffer. In two cases it then calls FlipToGDISurface with the
box open. It closes each box with EndDialog and writes `C:\FSBOX.TXT`,
which ends with `done`.

`build.sh` builds it with Open Watcom 2.0 beta (the build of 2026-10-01).
Two runs of `tools/guest_probe.py` (`docs/guest-probes.md`), 2026-12-23,
in 86Box 6.0, and one on rust-dos:

- `results-win98se-s3-86box.txt`: the standard machine, an S3 ViRGE, with
  DirectX 6.1. Its 16-bit mode has 5 bits of green.
- `results-win98se-dx9c-v3-86box.txt`: a Voodoo3 3000 PCI with 3dfx's
  driver, and DirectX 9.0c.
- `results-rust-dos.txt`: the built-in Windows 98 SE with `machine=svga_s3`,
  on a build of a89b4f170.

## Results

The same on both machines:

| Box | In front of the program's window | On the screen |
|---|---|---|
| no owner, MB_ICONHAND, with MB_SETFOREGROUND too | no | no |
| no owner, MB_TOPMOST or MB_SYSTEMMODAL | yes | only while GDI's surface is the front |
| owned by the program's window | yes | only while GDI's surface is the front |

- DirectDraw has made the program's window topmost. A box with no owner
  isn't, so it opens behind that window, which covers the screen. It is
  the foreground window all the same.
- Windows doesn't flip to GDI's surface for a box. After one flip that
  surface is the back buffer, and a box in front of the window is drawn
  there, where nobody sees it. FlipToGDISurface with the box open brings
  it to the screen, but for a box that is behind the window.
- An MB_TASKMODAL box with no owner is behind the window too. After it,
  another program's window is in the foreground, and Lock gives
  DDERR_SURFACELOST for both surfaces.

rust-dos gives the same order of windows, foreground window, GDI surface
and place of the box in every case. The box's style bits and the shades
differ. After the MB_TASKMODAL box no window is in the foreground, as no
other program runs, and GetGDISurface finds no surface.
