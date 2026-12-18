# Voodoo3 Direct3D guard-band caps

## Reproduce the reference

1. Use 86Box 6.0 build 9001 with the AOpen AX6BC (Intel 440BX and Award
   BIOS), Pentium II Deschutes 350 MHz, dynamic recompiler enabled, 128
   MiB RAM, Voodoo3 3000 PCI (`voodoo3_3k_pci`), Sound Blaster 16 PnP,
   PS/2 keyboard and mouse, and an IDE disk.
2. Settle device detection in Windows 95 OSR2.5 (build 1111 C) with the
   3dfx Voodoo3 display driver 4.12.01.0666, then install the Microsoft
   DirectX 8.0a redistributable and restart. In the measured guest,
   DDRAW.DLL, D3DIM700.DLL and D3D8.DLL reported version 4.08.00.0400;
   the display driver was 3DFX32V3.DLL, PCI 121a:0005, revision 00.
3. Run `build.cmd` from an x86 Native Tools Command Prompt for Visual
   Studio 2022 with Python on PATH. The measured executable was built
   with MSVC 14.44 and had XXH3-128
   `92b0a31ad16bd1e1f47de0635acc998c`. The script sets the PE OS and
   subsystem versions to 4.0 with the repository's `subsys.py`.
4. Run `CAPS.EXE` in the guest and read `C:\V3CAPS.TXT`. The probe
   verifies the OS, DirectX and display driver before making the caps
   queries. It requests a temporary 640x480x16 display mode. That
   request succeeded; the D3D8 adapter reported 800x600, format 23
   (`R5G6B5`), and refresh value 0.

## Results

`win95-dx8a.txt` contains the probe's output with LF line endings. The
tuples below are left, top, right, bottom.

| API | HAL enumeration or adapter | HAL device | RGB | Reference |
|---|---|---|---|---|
| Direct3D 6 (`IDirect3D3`, `IDirect3DDevice3`) | `(0, 0, 0, 0)` | `(0, 0, 0, 0)` | `(-32768, -32768, 32767, 32767)`, enumeration and device | `(-32768, -32768, 32767, 32767)`, device |
| Direct3D 7 | `(0, 0, 0, 0)` | `(0, 0, 0, 0)` | `(-4096, -4096, 4095, 4095)`, enumeration and device | `(-32768, -32768, 32767, 32767)`, device |
| Direct3D 8 | `(0, 0, 0, 0)` | `(0, 0, 0, 0)` | No RGB device type queried | `(-32768, -32768, 32767, 32767)`, adapter and device |

Direct3D 6 HAL values come from the hardware descriptor. RGB and
reference values come from software descriptors; their hardware
descriptors had no flags. Direct3D 6 and 7 did not enumerate the
reference device, but explicit creation and `GetCaps` succeeded.
Direct3D 8 device creation uses software vertex processing for both
HAL and reference rasterizers. Every successful caps query logged an
extents adjustment of 0. The probe does not draw and does not measure
the renderer's clipping limits, Banshee or Direct3D 9.

## Run on the built-in Windows

Build with `build.cmd /DBUILTIN_WINDOWS` to allow a different runtime
and driver identity. Run `CAPS.EXE` on the built-in Windows with
`machine=svga_voodoo3`. The HAL output can be compared with the
reference above. The Win32 regression tests separately exercise the
Banshee and Direct3D 9 queries.
