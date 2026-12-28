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
`CreateDevice` take it, and from the 16-bit device it tries `Reset`
to X8R8G8B8. Before the devices it lists the adapter's display modes
(`GetAdapterModeCount`, `EnumAdapterModes`) and asks, with no device,
for an adapter format of R5G6B5 and of X8R8G8B8: `CheckDeviceType` in
a window with an R5G6B5, X8R8G8B8 and A8R8G8B8 back buffer, each
format's `CheckDeviceFormat` as a render-target texture and as a plain
texture, and `CheckDepthStencilMatch` for those three targets with D16
and D24X8. The log is `C:\PRB\D3DRT.TXT`.

`d3d9rt.c` sets the desktop to 640x480x16 and asks Direct3D 9 the same
questions, and, also with no device, the mode counts of R5G6B5 and
X8R8G8B8, `CheckDeviceFormatConversion` between R5G6B5, X8R8G8B8 and
A8R8G8B8, and a full-screen `CreateDevice` with A8R8G8B8, X1R5G5B5 and
an unknown format, and with five back buffers of X8R8G8B8 and of
R5G6B5. Its log is `C:\PRB\D3D9RT.TXT`. `build.sh` builds `D3DRT.EXE`
and `D3D9RT.EXE` with MinGW's 32-bit compiler, without the C runtime.
They load D3D8.DLL and D3D9.DLL at run time. `D3DRT.EXE` asks for
DirectX 8.1's SDK version (220), then DirectX 8.0's (120).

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
  Both ran from the image's 640x480 desktop in 256 colours (P8); the
  checks with no device name their adapter format.
- `results-d3d9-win98se-dx9c-v3-86box.txt`: Direct3D 9 on the same
  machine, from a 640x480x16 desktop. `CreateDevice` fails with
  `E_OUTOFMEMORY` in 640x480x16, with and without a depth buffer, so
  the card gives Direct3D 9 no device, and only the questions that need
  none have answers.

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
  render-target cube texture is made (the card has no cube maps).

So `CreateTexture` with `D3DUSAGE_RENDERTARGET` makes a texture only of
a format that `CheckDeviceFormat` and `CreateRenderTarget` take as a
render target.

The card has no 32-bit mode for Direct3D: `EnumAdapterModes` lists 22
modes, from 320x200 to 2046x1536, all R5G6B5, `CheckDeviceType`
answers `D3DERR_NOTAVAILABLE` for X8R8G8B8, and `CreateDevice` and
`Reset` to it fail with `D3DERR_INVALIDCALL`. With X8R8G8B8 as the
adapter format, `CheckDeviceType`, `CheckDeviceFormat` and
`CheckDepthStencilMatch` answer `D3DERR_NOTAVAILABLE` to everything.

With R5G6B5 as the adapter format, with no device:

- `CheckDeviceType` in a window takes only an R5G6B5 back buffer.
- `CheckDepthStencilMatch` takes D16 with an R5G6B5 or an X8R8G8B8
  target, and answers `D3DERR_INVALIDCALL` for D24X8 and for an
  A8R8G8B8 target.
- `CheckDeviceFormat` gives the answers it gives with a device.

Direct3D 9 gives the same answers to these, has 22 R5G6B5 modes and no
X8R8G8B8 one, and `CheckDeviceFormatConversion` takes R5G6B5 to itself
and any of X8R8G8B8 and A8R8G8B8 to either. A full-screen
`CreateDevice` answers `D3DERR_NOTAVAILABLE` for an A8R8G8B8 or
X1R5G5B5 back buffer, and for X8R8G8B8 even with five back buffers,
and `D3DERR_INVALIDCALL` for an unknown format and for five R5G6B5
back buffers: it looks at a known format before the count.

## In rust-dos

`results-rust-dos-main.txt` and `results-d3d9-rust-dos-main.txt` are
the probes on main before the change (45563112b), on the built-in
Windows 98 SE with `machine=svga_voodoo3`; `results-rust-dos.txt` and
`results-d3d9-rust-dos.txt` are with the change (the code of the
commit that last changed them). Both runs used
`tools/guest_probe.py --no-86box --rust-dos-set machine=svga_voodoo3`.
The main files are from the probe before it asked the questions that
need no device.

On main, `CreateTexture` with `D3DUSAGE_RENDERTARGET` made a texture of
R8G8B8, X1R5G5B5, A1R5G5B5, A4R4G4B4 and X4R4G4B4, which
`CheckDeviceFormat` and `CreateRenderTarget` refuse as render targets,
and all three calls took X8R8G8B8 and A8R8G8B8 as render targets. The
modes included 32-bit ones, and `CheckDeviceType` and `CreateDevice`
took them. With the change a Voodoo takes only R5G6B5 as a render
target or a full-screen back buffer, lists only 16-bit modes and
answers a 32-bit adapter format with `D3DERR_NOTAVAILABLE`, and these
answers are those of Windows, in Direct3D 8 and Direct3D 9, the
full-screen `CreateDevice` cases of Direct3D 9 and Direct3D 8's
`Reset` included.

On the ToadForce the render-target formats are those of its own
specification (`docs/toadforce.md`, "Render target formats"): R5G6B5,
X8R8G8B8 and A8R8G8B8.

rust-dos still differs from the Voodoo3 in answers the change leaves as
they were on main (#4850): plain texture formats; the modes' refresh
rates and those above 1600x1200; a windowed `CheckDeviceType`, which
takes X8R8G8B8 and A8R8G8B8 back buffers with an R5G6B5 adapter format
(`resource::window_format`); `CheckDeviceFormatConversion` between
X8R8G8B8 and A8R8G8B8; and a Direct3D 9 device. A windowed device keeps
main's render targets of X8R8G8B8 and A8R8G8B8
(`resource::device_target`), which `CheckDeviceFormat` refuses. The
Banshee, which rust-dos treats as the Voodoo3, cube render targets on a
card with cube maps, windowed devices and a 32-bit desktop rest on no
probe (#4847).
