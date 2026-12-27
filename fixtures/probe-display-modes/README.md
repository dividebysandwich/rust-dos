# Probe: the display modes of a Voodoo3's Windows drivers

`ddmodes.c` lists the modes that EnumDisplaySettings and DirectDraw's
EnumDisplayModes give, the latter with DirectDraw 1 and 7. Then it asks
SetDisplayMode (DirectDraw 1, full screen) and ChangeDisplaySettings for
24 sizes, each at 8, 16, 24 and 32 bits. For each mode set it logs the
mode DirectDraw reports, the screen's size, the primary surface's and
its back buffer's pitch, and how often WaitForVerticalBlank returns in a
second. `sh build.sh` builds `DDMODES.EXE`, which writes
`C:\PRB\PRB.TXT`.

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put fixtures/probe-display-modes/DDMODES.EXE='C:\PRB\DDMODES.EXE' \
        --run 'C:\PRB\DDMODES.EXE' --log 'C:\PRB\PRB.TXT' --done done \
        --out RESULTS

The three results are from a Voodoo 3 3000 PCI in 86Box 6.0, with a
desktop of 640x480:

- `results-win98se-dx7-v3-666-86box.txt`: Windows 98 SE with DirectX 7
  and 3dfx's driver 4.12.01.0666.
- `results-win98se-dx9c-v3-1151-86box.txt`: Windows 98 SE with DirectX
  9.0c and 3dfx's driver 4.11.01.1151.
- `results-win95-v3-86box.txt`: Windows 95 with 3dfx's Voodoo3 driver,
  whose version wasn't noted.

What they show:

- **The list of DirectDraw** has 63 modes with the driver 4.12.01.0666
  and on Windows 95, the same ones: 21 sizes from 320x200 to 1920x1440,
  each at 8, 16 and 32 bits, by depth and then by size. The driver
  4.11.01.1151 has 73. It adds 2046x1536 and 24-bit modes, and lacks 32
  bits for 320x240, 400x300, 512x384, 640x400, 960x720 and 1280x960. The
  list is the same with and without full screen, with DDSCL_ALLOWMODEX
  and through IDirectDraw7.
- **SetDisplayMode** sets every mode listed, and refuses the others with
  DDERR_INVALIDMODE, 400x256 and 320x400 among them.
- **EnumDisplaySettings** gives those modes from 640x480 up, without the
  two sizes that are 720 wide and the 24-bit ones. Its first mode is
  640x480 with 4 bits.
- **ChangeDisplaySettings** on Windows 98 SE sets just the modes that
  DirectDraw lists, those that EnumDisplaySettings leaves out included.
  On Windows 95 it does that at the desktop's own depth, and answers
  DISP_CHANGE_RESTART for the others. A mode that isn't listed gets
  DISP_CHANGE_BADMODE on Windows 98 SE and DISP_CHANGE_FAILED on Windows
  95.

The built-in Windows has the list of the driver 4.12.01.0666 on a
Voodoo3, up to 1600x1200, the most that the emulated card's monitor
takes. It differs in the mode with 4 bits, which it doesn't list, in the
pitches, in the refresh rates and in ChangeDisplaySettings' answers on
Windows 95 (#5509).
