# DirectDraw GetDisplayMode buffer sizes

Run on Windows 98 SE in 86Box 6.0 build 9001 (AOpen AX6BC, Pentium II
350 MHz, S3 ViRGE, 128 MB). The stock DirectX 6.1 probe uses
IDirectDraw and IDirectDraw4. The DirectX 7 probe also checks IDirectDraw2
and IDirectDraw7 and logs the extended fields for a 124-byte buffer.

With Open Watcom's Win32 headers and libraries configured, build either
source with:

    wcl386 -q -bt=nt -l=nt_win -fe=DDMODE.EXE ddmode-dx7.c ddraw.lib

Run the matching Windows image through the script, which privately
copies the image and starts the probe from WIN.INI:

    rust-dos-lock shared --name ddraw-display-mode -- python tools/guest_probe.py --kind windows --image W98SE-DX7.img --put 'DDMODE.EXE=C:\PRB\DDMODE.EXE' --run 'C:\PRB\DDMODE.EXE' --log 'C:\PRB\DDMODE.TXT' --done done

The two accepted input sizes are 108 and 124 bytes. The returned size is
108 for interfaces 1 and 2, and 124 for interfaces 4 and 7. A 108-byte
input leaves the following bytes alone. A 124-byte input zeros the four
extra DWORDs even through interfaces 1 and 2. Invalid sizes leave the
buffer unchanged in the DirectX 7 probe.

For successful calls the DirectX 7 probe's tail counter starts at byte
108, so 16 means all four extra DWORDs changed. For errors it counts
from byte four, just after the returned size. The stock probe's tail
counter starts at the end of the declared buffer (or byte four).
