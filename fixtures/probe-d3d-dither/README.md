# What 3dfx's Direct3D driver sets for dithering on a Voodoo3

`D3DDITH.EXE` reads the registers of a Voodoo3 after Direct3D draws, to
show which dithering 3dfx's driver asks the card for. Issue #2090.

It draws full screen at 640x480 in 16 bits on the HAL. After each draw it
locks the back buffer, which waits for the card, and logs fbzMode,
alphaMode and fbzColorPath with some of the pixels:

- through `IDirect3DDevice2`, opaque greys, and 1 to 40 layers of a faint
  grey added to a sky blue or mixed with it;
- through `IDirect3DDevice2`, `IDirect3DDevice3` and, with DirectX 7,
  `IDirect3DDevice7`, opaque and blended draws, alpha-tested and
  colour-keyed ones, with a texture and without, each with DITHERENABLE
  on and off;
- a colour fill by Blt, and the devices' clears.

The registers are in the page tables, which only ring 0 can read, so the
program sets an interrupt gate of its own for a moment. Run it only in an
emulated machine. It also logs the driver's "Alpha Blending" setting
(`SSTH3_ALPHADITHERMODE`: 1 Automatic, 2 Sharper, 3 Smoother). The log is
`C:\PRB\D3DDITH.TXT`.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with an image that has 3dfx's driver for the Voodoo3:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d-dither/d3ddith.exe=C:\PRB\D3DDITH.EXE' \
        --run 'C:\PRB\D3DDITH.EXE' --log 'C:\PRB\D3DDITH.TXT' \
        --done done --out OUT --work WORK

- `results-win98se-1151-86box.txt`: Windows 98 SE, DirectX 6.1, 3dfx's
  driver 4.11.01.1151.
- `results-win98se-666-86box.txt`: the same with DirectX 7 and the driver
  4.12.01.0666.

The registers are what the driver writes. The pixels are 86Box's own
drawing and say nothing about the card's.

## What the driver sets

The bits of fbzMode are those of the Voodoo3 specification, section 8.24:
bit 8 turns dithering on, bit 11 picks the 2x2 matrix, bit 19 subtracts
the dither from the target's colour before a blend.

| Draw | fbzMode | Dithering |
|---|---|---|
| any, DITHERENABLE on | 00010B61 | 2x2, no subtraction |
| any, DITHERENABLE off | 00010A61 | none |
| Clear2 and Direct3D 7's Clear | 00000200 | none |

Colour-keyed draws add bit 1, the chroma key. The rest is the same for
each blend and test, with a texture and without, on the devices of
Direct3D 5, 6 and 7, and with both drivers. The 4x4 matrix and the
subtraction never appeared. A clear and a Blt's colour fill leave the
colour's own 5-6-5 value in each pixel.

A freshly installed driver has the setting on 1, Automatic, in both
versions. The other two weren't measured. `IDirect3DDevice7` was measured
with 4.12.01.0666 alone, as DirectX 6.1 has none.

This probe hasn't run on a Banshee, or on a Voodoo Graphics or Voodoo2,
whose Direct3D drivers are others. The Voodoo2's set bits 8 and 11 and
left bit 19 off in all six states of a saved scene of Omikron, which
rust-dos ran with 3dfx's driver (V10 to V15 in `src/voodoo/raster.rs`).
