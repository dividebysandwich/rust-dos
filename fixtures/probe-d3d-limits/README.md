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
dwMaxBufferSize and dwMaxVertexCount. For FindDevice and GetCaps, the
suffix 0 means both limit flags start clear and 1 means both start set.
Each call seeds the hardware and software counts and buffer sizes with
distinct nonzero values outside the observed range.

FindDevice gets room for two 172, 204 or 252 byte descriptors on each
interface. Both nested sizes start with invalid values to distinguish
a returned size from an unchanged field. GetCaps gets every pair of
these sizes. Each DWORD after the requested ends through byte 252 has
its own marker. The changed count reports how many markers the call
overwrote.

Each successful search spaces the descriptors according to the outer
size. Their own sizes match the interface (172, 204 and 252 bytes).
GetCaps returns 252 in both headers for all nine size combinations
and leaves every marker intact.

- The HAL (84e63de0) has both flags clear and values 0 and 1024 in both
  descriptors. The synthetic ToadForce uses the Voodoo3 profile.
  Banshee and add-on 3dfx boards retain their previous HAL limits
  until their own drivers can be measured.
- RGB (a4665c60) and Ramp (f2086b20) have both flags set and values 0 and
  2021 in their software descriptor. Their hardware limits are zero.
  IDirect3D3 neither lists nor creates Ramp. IDirect3D2 also lists MMX
  (881949a1), which the emulator does not implement.
