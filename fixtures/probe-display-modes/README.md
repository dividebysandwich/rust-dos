# Probe: the display modes of a Voodoo3's Windows driver

`ddmodes.c` lists the modes that EnumDisplaySettings and DirectDraw's
EnumDisplayModes give, then sets a few sizes at 8, 16, 24 and 32 bits
with SetDisplayMode (DirectDraw 1, full screen), and three of them with
ChangeDisplaySettings. After each it logs the mode DirectDraw reports,
the screen's size, and the primary surface's and its back buffer's
pitch. `sh build.sh` builds `DDMODES.EXE`, which writes
`C:\PRB\PRB.TXT`.

    python tools/guest_probe.py --kind windows --image W98SE-V3.img \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put fixtures/probe-display-modes/DDMODES.EXE='C:\PRB\DDMODES.EXE' \
        --run 'C:\PRB\DDMODES.EXE' --log 'C:\PRB\PRB.TXT' --done done \
        --out fixtures/probe-display-modes/results-win98se-voodoo3-86box.txt

`results-win98se-voodoo3-86box.txt` is from Windows 98 SE with DirectX
6.1 and 3dfx's driver 4.11.01.1151, on a Voodoo 3 3000 PCI in 86Box 6.0,
with a 640x480 desktop at 8 bits.

What it shows:

- EnumDisplayModes gives 73 modes, the same with and without full screen
  and with DDSCL_ALLOWMODEX: 22 sizes from 320x200 to 2046x1536 at 8
  bits, the same 22 at 16, then 14 at 24 and 15 at 32. 320x240, 400x300,
  512x384, 640x400, 960x720 and 1280x960 have 8 and 16 bits only.
- SetDisplayMode sets the listed modes it was asked for, and refuses the
  others with DDERR_INVALIDMODE: 320x240, 400x300, 512x384, 640x400 and
  960x720 at 24 and 32 bits, and 400x256 and 320x400 at any depth.
- EnumDisplaySettings lists no size below 640x480 and none that is 720
  wide, and no 24-bit mode. ChangeDisplaySettings still sets 320x240,
  400x300 and 512x384 at 16 bits.

The built-in Windows has the same lists on a Voodoo3 up to 1600x1200,
without the 24-bit modes and without EnumDisplaySettings' 640x480 in 16
colours. Its surfaces are packed (400x300 at 16 bits has a pitch of 800),
where the driver's primary surfaces at 16 bits have a pitch of 1024 or
2048.
