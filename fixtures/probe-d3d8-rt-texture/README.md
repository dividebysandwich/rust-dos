# Direct3D 8 render-target formats on a Voodoo3

This probe is for #4837. Devastation, in 16-bit colour, makes its
render-target textures with
`CreateTexture(256, 256, 1, D3DUSAGE_RENDERTARGET, D3DFMT_A4R4G4B4,
D3DPOOL_DEFAULT)`. rust-dos made that texture on the Voodoo3, although
its `CheckDeviceFormat` and `CreateRenderTarget` refuse A4R4G4B4 as a
render target. The probe asks Windows 98 SE's D3D8.DLL on a Voodoo3
what these calls answer, for each format.

`d3drt.c` makes a HAL device with software vertex processing, full
screen at 640x480 in R5G6B5, on a popup window of its own. For each
of 27 formats (the RGB, palette, luminance, bump, YUV and DXT ones of
Direct3D 8) it logs:

- `CheckDeviceFormat` with `D3DUSAGE_RENDERTARGET` for a texture and
  for a surface, and with no usage for a texture;
- `CreateTexture` of 256x256, one level, with `D3DUSAGE_RENDERTARGET`
  in the default pool and in the managed pool, and with no usage in the
  default pool, with the level's format, usage and pool where it made
  one;
- `CreateCubeTexture` with `D3DUSAGE_RENDERTARGET` in the default pool;
- `CreateRenderTarget` of 256x256, no multisampling, not lockable.

Each create call's out pointer starts at 12345678h: the log says
whether the call left it there, cleared it (`null`) or set it. Then it
does the same in a 32-bit mode (X8R8G8B8), if `CheckDeviceType` and
`CreateDevice` take it. Before the modes it lists the adapter's display
modes (`GetAdapterModeCount`, `EnumAdapterModes`). The log is
`C:\PRB\D3DRT.TXT`.

`d3d9rt.c` asks Direct3D 9 the same questions, after it sets the
desktop to 640x480x16; its log is `C:\PRB\D3D9RT.TXT`. `build.sh` builds `D3DRT.EXE` and `D3D9RT.EXE`
with MinGW's 32-bit compiler, without the C runtime. They load D3D8.DLL
and D3D9.DLL at run time. `D3DRT.EXE` asks for DirectX 8.1's SDK
version (220), then DirectX 8.0's (120).

## Running it

From the repository's root, with the images that `docs/guest-probes.md`
describes, a Voodoo 3 3000 PCI as the graphics card:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d8-rt-texture/D3DRT.EXE=C:\PRB\D3DRT.EXE' \
        --run 'C:\PRB\D3DRT.EXE' --log 'C:\PRB\D3DRT.TXT' \
        --done done --out OUT --work WORK

and the same with `D3D9RT.EXE` and `D3D9RT.TXT`. The images have
Windows 98 SE and 3dfx's driver 4.11.01.1151, in 86Box 6.0:

- `results-win98se-dx8a-v3-86box.txt`: Direct3D 8 with DirectX 8.0a
  (D3D8.DLL 4.08.00.0400, which takes only SDK version 120).
- `results-win98se-dx9c-v3-86box.txt`: Direct3D 8 with DirectX 9.0c of
  October 2006 (D3D8.DLL 4.09.00.0904), as Devastation's setup
  installs a DirectX 9. Every answer is the one DirectX 8.0a gave.
- `results-d3d9-win98se-dx9c-v3-86box.txt`: Direct3D 9 on the same
  machine, from a 640x480x16 desktop. `CreateDevice` fails with
  `E_OUTOFMEMORY` in 640x480x16, with and without a depth buffer, as it
  did in a run from the image's 256-colour desktop, so the card gives
  Direct3D 9 no device and the run has no answers to the questions.

## What Windows does

In 640x480x16:

- `CheckDeviceFormat` takes only R5G6B5 as a render target, for a
  texture and for a surface.
- `CreateTexture` with `D3DUSAGE_RENDERTARGET` in the default pool
  makes an R5G6B5 texture, and refuses every other format with
  `D3DERR_INVALIDCALL`, A4R4G4B4 among them, also the formats it makes
  as plain textures (A1R5G5B5, A4R4G4B4, R3G3B2, A8R3G3B2, P8, L8,
  A8L8, A4L4). It clears the out pointer.
- `CreateRenderTarget` makes R5G6B5 and refuses the others with
  `D3DERR_INVALIDCALL`, clearing the out pointer.
- In the managed pool every render-target texture is refused, and no
  cube texture is made (the card has none).

So `CreateTexture` with `D3DUSAGE_RENDERTARGET` makes a texture only of
a format that `CheckDeviceFormat` and `CreateRenderTarget` take as a
render target.

The card has no 32-bit mode for Direct3D: `EnumAdapterModes` lists 22
modes, from 320x200 to 2046x1536, all R5G6B5, `CheckDeviceType`
answers `D3DERR_NOTAVAILABLE` for X8R8G8B8, and `CreateDevice` fails.

## In rust-dos

`results-rust-dos-main.txt` and `results-d3d9-rust-dos-main.txt` are
the probes on main before the change (45563112b), on the built-in
Windows 98 SE with `machine=svga_voodoo3`; `results-rust-dos.txt` and
`results-d3d9-rust-dos.txt` are with the change. Both runs used
`tools/guest_probe.py --no-86box --rust-dos-set machine=svga_voodoo3`.

On main, `CreateTexture` with `D3DUSAGE_RENDERTARGET` made a texture of
R8G8B8, X1R5G5B5, A1R5G5B5, A4R4G4B4 and X4R4G4B4, which
`CheckDeviceFormat` and `CreateRenderTarget` refuse as render targets,
and all three calls took X8R8G8B8 and A8R8G8B8 as render targets. The
modes included 32-bit ones, and `CheckDeviceType` and `CreateDevice`
took them. With the change a Voodoo takes only R5G6B5 as a render
target or a full-screen back buffer and lists only 16-bit modes, and
the answers are those of Windows: in Direct3D 8 a 32-bit full-screen
`CreateDevice` fails with `D3DERR_INVALIDCALL`, in Direct3D 9 with
`D3DERR_NOTAVAILABLE`. Direct3D 9's mode list is Direct3D 8's, which
the probe doesn't ask Direct3D 9 for.

The probe makes only full-screen devices. A windowed device's back
buffer keeps main's formats on every card (R5G6B5, X8R8G8B8 and
A8R8G8B8, a Voodoo drawing the 32-bit ones through 16-bit shadows), as
what the Voodoo3 does in a window is open (#4847).

On the ToadForce the render-target formats are those of its own
specification (`docs/toadforce.md`, "Render target formats"): R5G6B5,
X8R8G8B8 and A8R8G8B8.

rust-dos still differs from the Voodoo3 in calls the change doesn't
touch: it makes plain textures of some formats the card refuses and
refuses some it makes, and it gives Direct3D 9 a device. The probe
covers only the Voodoo3; the Banshee, which rust-dos treats the same,
and cube render targets on a ToadForce rest on no probe (#4847).
