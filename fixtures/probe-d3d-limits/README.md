# Legacy Direct3D execute-buffer limits

Windows 98 SE, DirectX 6.1 and the Voodoo3 3000 PCI driver 4.11.01.1151,
on the standard 86Box 6.0 guest-probe machine with the card below.

From an MSVC x86 tools prompt at the root of the checkout, with BUILD
set to an empty build folder, IMAGE to the installed guest image, BOX
to 86Box and WORK to a new work folder, run

```bat
cl /nologo /O2 /GS- /Zl /arch:IA32 /Fo%BUILD%\limits.obj /Fe%BUILD%\limits.exe fixtures\probe-d3d-limits\limits.c /link /nodefaultlib /entry:start /subsystem:windows kernel32.lib user32.lib ddraw.lib
python fixtures/probe-kernel32-win98/subsys.py %BUILD%\limits.exe
rust-dos-lock shared --name limits -- python tools/guest_probe.py --kind windows --image %IMAGE% --86box %BOX% --set Video.gfxcard=voodoo3_3k_pci --put %BUILD%\limits.exe=C:\LIMITS.EXE --run C:\LIMITS.EXE --log C:\LIMITS.TXT --done done --work %WORK% --out %BUILD%\results.txt
```

The probe selects 640 by 480 at 16 bits and creates a 64 by 64 offscreen
3D surface. For IDirect3D, IDirect3D2 and IDirect3D3 it enumerates devices,
searches by GUID and calls GetCaps on each device it can create. The
first device comes from the surface, and the later interfaces use
CreateDevice.

In `results.txt`, the device is the first DWORD of its GUID. For both
descriptors, the fields are dwSize, dwFlags masked to 0x600 (hex), then
dwMaxBufferSize and dwMaxVertexCount. Each series of GetCaps calls uses
172, 204 and 252 bytes, in that order. Each shorter input has a marker
just beyond its declared end. It stays at abcdef even though GetCaps
returns 252 in dwSize. The enumeration and search use each interface's
own descriptor size.

For FindDevice and GetCaps, the suffix 0 means both limit flags start
clear and 1 means both start set. Each call seeds the hardware and
software counts and buffer sizes with distinct nonzero values outside
the observed range. In each pair both calls returned the same limits.

- The HAL (84e63de0) has both flags clear and values 0 and 1024 in both
  descriptors. The emulator uses this Voodoo3 result for its common HAL
  profile, including the synthetic ToadForce.
- RGB (a4665c60) and Ramp (f2086b20) have both flags set and values 0 and
  2021 in their software descriptor. Their hardware limits are zero.
  IDirect3D3 neither lists nor creates Ramp. IDirect3D2 also lists MMX
  (881949a1), which the emulator does not implement.
