# DirectDraw Blt alpha flags

The probe runs Windows 98 SE with DirectX 7 (DDRAW.DLL 4.07.00.0700)
in 86Box 6.0 build 9001. Both surfaces inherit the display format.
The source is in system memory, and the destination is tested in both
video memory (caps 00004000) and system memory (caps 00000800).

- `results.txt` uses the standard S3 ViRGE PCI, with RGB555.
- `results-win98se-voodoo3.txt` uses a Voodoo3 3000 PCI and the 3dfx
  1.07.00 reference package (3dfx32v3.dll 4.12.01.0666), with RGB565.
  This includes Kawasaki ATV PowerSports' legacy system-to-video blit
  with flags 10 hex and a null DDBLTFX.

For each pair the probe calls Blt on IDirectDrawSurface and revisions
2, 3, 4 and 7. The result columns are the effects case, Blt flags,
Blt HRESULT, read-back HRESULT and the two destination words. Case 0
passes no DDBLTFX, case 1 supplies the correct size, case 2 sets
dwSize to zero, and case 3 adds surface pointers to the correctly
sized structure for flags that specify a surface override.

On both adapters, for every revision and both destination memory types, the individual
and combined alpha flags tested copy the source words F81F and 07E0
with a correctly sized DDBLTFX. With a null DDBLTFX, each of the four
override bits (02, 08, 40 and 100 hex) requires it. Other alpha flags,
including 10 hex on its own or with WAIT, copy with a null pointer.
A supplied DDBLTFX with size zero fails even for the plain WAIT blit.
Validation failures return 80070057 and leave both destination words
at their initialized value 001F.

## Supplemental effects checks

`fx-probe.c` uses the original surface interface and reads the two
destination words after each call. Every declared size (0, 96, 100,
104) is backed by an allocated 108-byte object. Cases include ordinary
WAIT, source color keys and overrides, SRCCOPY ROP, color fill and an
edge flag with a source color key. The alpha cases supply intermediate
constant alpha values, use individual transparency modifiers and point
at alpha-bearing surfaces for the override cases where available.

The results on the S3 and Voodoo3 match in all 180 cases per adapter.
Both use system-to-video and video-to-video in the display format, and
system-to-system A1R5G5B5. A declared size of 100 copies, keys or fills
as requested, and the alpha flags produce the same pixels as their
copy or keyed copy controls. Sizes 0, 96 and 104 return 80070057 and
leave the destination words untouched. The logs are
`results-fx-win98se-s3.txt` and `results-fx-win98se-voodoo3.txt`.

Microsoft documents the flags under the Parameters section of
[IDirectDrawSurface::Blt](https://learn.microsoft.com/en-us/previous-versions/ms785070(v=vs.85)).
The Parameters section of
[IDirectDrawSurface7::Blt](https://learn.microsoft.com/en-us/windows/win32/api/ddraw/nf-ddraw-idirectdrawsurface7-blt)
lists the alpha flags as unimplemented. The probe records the actual
HRESULT and pixel behavior of these flags.

## Build and run

Build the C probe with Open Watcom on Windows, with WATCOM and
INCLUDE set for the Windows compiler and headers.

```text
wcc386 -bt=nt -s probe.c
wlink system nt_win option start=entry_ name atvblt.exe file probe.obj library ddraw.lib
```

On an installed Windows 98 SE DirectX 7 probe image, run under
the shared machine lock. The default S3 ViRGE PCI machine needs
no additional driver installation.

```sh
rust-dos-lock shared --name ddraw-edge -- python tools/guest_probe.py \
    --kind windows --image w98se-dx7.img --put atvblt.exe=ATVBLT.EXE \
    --run 'C:\ATVBLT.EXE' --log ATVBLT.LOG --done done --out results.txt
```

For the Voodoo3, use a Windows 98 SE DirectX 7 image with 3dfx's driver
installed and add `--set Video.gfxcard=voodoo3_3k_pci`. The driver
version is the one listed in the [Windows 9x setup guide](../../docs/win9x-howto.md).

To run the supplemental probe, build `fx-probe.c` as `atvfx.exe`.
Use `--put atvfx.exe=ATVFX.EXE --run 'C:\ATVFX.EXE' --log ATVFX.LOG`
in place of those three options, and choose a different output file.

## Drawing flag controls

Build `drawing-probe.c` with the same commands as the supplemental
probe, naming the executable `atvdraw.exe`. Run it as `ATVDRAW.EXE`
with `ATVFX.LOG` as its result file. The native run used the same
Windows 98 SE DirectX 7 Voodoo3 setup. The two rust-dos runs used the
Voodoo3 configuration with 98 SE on main 8bf9b4592 and branch
c75a2d219. The rust-dos excerpts contain the two video-destination
pairs, where destination color key registration succeeded on all
three systems.

For both pairs, Windows and the branch reject an effects size of
zero with 80070057 and preserve the destination. On main the plain
copy and destination-key blit accept the zero size. At size 100,
the branch matches the native fill, source-key override, and raster
copy, with or without the alpha edge flag. Main returns 887600B4
for all three when the alpha edge flag is present.

The size-100 destination-key blit succeeds on all three systems.
Native Windows leaves 001F 03E0, and both rust-dos builds produce
F81F 03E0. That pixel difference predates the validation change.
