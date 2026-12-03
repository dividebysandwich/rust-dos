# Which devices DirectX 7 lists, and what it does with the Ramp GUID

`d3dprobe.c` asks DirectX for its Direct3D devices through IDirect3D,
IDirect3D2, IDirect3D3 and IDirect3D7, and writes what it got to
`C:\D3DPROBE.TXT`:

- each interface's `EnumDevices` list: GUID, name, description and the
  color models of the HAL and HEL descriptions;
- `FindDevice` of IDirect3D, 2 and 3 with no flags, for any software
  device (D3DFDS_HARDWARE with `bHardware` FALSE) and for D3DCOLOR_MONO;
- IDirect3D3's `EnumZBufferFormats` for the Ramp and the RGB device;
- IDirect3D3's `CreateDevice` with the Ramp and the RGB GUID, and
  IDirect3D2's with the Ramp GUID, on a 64x64 surface in system memory.

It was written for #2862: The Sims (2000) lists the devices through
IDirect3D and asks IDirect3D3 for each one's depth formats.

The tests `direct3d_6_lists_the_ramp_devices_depth_formats_but_doesnt_make_it`
and `find_device_gives_the_rgb_device_for_any_software_device` in
`tests/win32/win32_d3d_tests.rs` check the emulator against these
results.

## Build

```
i686-w64-mingw32-gcc -O1 -o d3dprobe.exe d3dprobe.c -lddraw -ldxguid -static -static-libgcc -Wall
```

MinGW-w64 GCC 10 (Ubuntu's `10-win32 20220113`). XXH3-128 of the
`d3dprobe.exe` that ran: `e2923a5fc10f64f33d30561e73991593`.

## Results

`results-win95-dx7.txt`, from 86Box 6.0: Windows 95 OSR2.5 with
DirectX 7.0 (DDRAW.DLL and D3DIM700.DLL 4.07.00.0700), a Voodoo3 3000
with 3dfx's driver, on an ax6bc board with a Pentium II. The probe ran
from WIN.INI's `run=` line after a normal start.

What it shows:

- IDirect3D lists Ramp, RGB and the HAL; IDirect3D2 lists those and the
  MMX device last; IDirect3D3 and IDirect3D7 list RGB and the HAL.
- FindDevice for any software device gives the RGB device through
  IDirect3D and IDirect3D3, and the MMX device through IDirect3D2, not
  the Ramp device listed first. A search for D3DCOLOR_MONO gives the
  Ramp device through IDirect3D and IDirect3D2, and fails with
  DDERR_NOTFOUND through IDirect3D3.
- IDirect3D3's EnumZBufferFormats succeeds for the Ramp GUID with one
  format, 16-bit depth, and gives the RGB device a 16-bit one and a
  32-bit one with stencil (DDPF_STENCILBUFFER).
- IDirect3D3's CreateDevice with the Ramp GUID fails with E_INVALIDARG
  (0x80070057); IDirect3D2's succeeds.
