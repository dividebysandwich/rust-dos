# A texture stage whose COLOROP is DISABLE

Croc 2 draws its plain coloured triangles with a texture still bound to
stage 0, COLOROP set to D3DTOP_DISABLE and ALPHAOP still naming the
texture. `d3dstage.c` shows what Direct3D draws for that, next to the
other operations.

Through IDirect3DDevice3 it draws a green quad with alpha C0 over a blue
64x16 R5G6B5 surface, on the RGB device and on the HAL. The bound
texture is red with alpha 88, the texture factor white with alpha 40.
For each pair of COLOROP and ALPHAOP out of DISABLE, SELECTARG1,
SELECTARG2 and MODULATE it logs the middle pixel with blending off, and
with SRCALPHA and INVSRCALPHA blending, which shows the alpha. ARG1 is
the texture or the texture factor, ARG2 the diffuse colour. It does all
of it again with no texture bound.

It then draws with two textures, the second white with alpha 44 on
stage 1 with COLOROP MODULATE, and logs the pixel for each pair of the
stages' ALPHAOPs with ValidateDevice's answer: once with stage 0's red
texture selected, once with a white one modulated, once with stage 0's
COLOROP DISABLE, and once with the diffuse alpha as stage 1's ARG2, which
is the current alpha else. "Other operations" pairs a DISABLE with ADD,
SUBTRACT and the modulating and blending operations. The alpha test there
lets the diffuse alpha pass and not the textures'. After it stage 1 takes
as alpha arguments the diffuse alpha and its texture's, and one of them
first with the current alpha second. Stage 0's texture is a 4-4-4-4 one and
a 5-6-5 one, which has no alpha. The last lines are single textures with a
colour key that all their texels have, or none. With two textures, stage
0's second argument is always CURRENT.

## Results

Both logs are from Windows 98 SE in 86Box with a Voodoo 3 3000 PCI:

- `results-win98se-dx61-v3-86box.txt`: its own DirectX 6.1 and 3dfx's
  driver 4.11.01.1151;
- `results-win98se-dx7-v3-86box.txt`: DirectX 7 and 3dfx's driver
  4.12.01.0666.

What they show on both devices and both drivers, except where a line
says otherwise:

- **With COLOROP DISABLE the whole stage is off**: the pixel has the
  diffuse colour (07E0), and blends by the diffuse alpha (0607 on the
  HAL, 05E7 on the RGB device), whatever ALPHAOP says and whether a
  texture is bound or not. A keyed texel is drawn too (07E0), where
  COLOROP SELECTARG1 leaves it out (001F).
- With ALPHAOP DISABLE and COLOROP on, the alpha is the diffuse one,
  also for the alpha test. Keyed texels are left out then too.
- With COLOROP DISABLE on stage 0, a stage 1 that is on isn't drawn
  either.
- With two textures, ALPHAOP DISABLE on stage 1 gives the diffuse alpha,
  whatever stage 0's is. So does a stage 1 that selects the diffuse alpha.
  One that modulates by it gives the product of the diffuse alpha and its
  other argument's: its texture's, or stage 0's for CURRENT. Only the
  diffuse alpha first and the texture's second gives the diffuse alone
  (below).
- With two textures and stage 1's ALPHAOP on, the HAL's alpha is what
  stage 1 makes of the two textures' alphas else, also with ALPHAOP DISABLE
  on stage 0, and has no diffuse alpha in it. The drivers draw the same
  for SELECTARG2 and MODULATE on stage 0, which ValidateDevice refuses
  (D3DERR_UNSUPPORTEDALPHAOPERATION).
- On the HAL with two textures, a stage 0 texture without alpha is opaque,
  also with TEXTUREMAPBLEND at its default MODULATE. The diffuse alpha
  comes in only where stage 1 asks for it.
- On the HAL, a stage 1 that has the diffuse alpha and its texture's as
  arguments, in this order, gets the diffuse alpha from SELECTARG1, and
  also from SELECTARG2 and MODULATE, which ValidateDevice refuses.
- The texture factor: the newer driver draws it, and validates it. The
  older one and the RGB device draw the diffuse colour and alpha in its
  place. rust-dos draws it.
- Without a texture, the two drivers differ from each other where
  COLOROP is SELECTARG2 and ALPHAOP is SELECTARG1 or MODULATE of the
  missing texture.

## What rust-dos does

`results-rust-dos-main.txt` is from rust-dos 407b0836c with a Voodoo3, and
`results-rust-dos-branch.txt` from the build with the change, both in
software (`--deterministic`). On main's HAL, COLOROP DISABLE with an ALPHAOP
that names the texture draws black (0000), the texture's red times the
diffuse green, and ALPHAOP DISABLE blends by the texture's alpha too. Of the
229 combinations on the HAL, 88 that main draws off are on the branch within
one step of rounding a channel of what one of the two drivers draws, and 101
more are so on both builds. The branch draws none worse than main. The other
40 are off on both:

- 38 that both drivers' ValidateDevice refuses (#5072). 16 have COLOROP
  MODULATE on both stages, where rust-dos multiplies the diffuse colour in,
  and three have COLOROP MODULATE2X, MODULATE4X or ADDSIGNED with ALPHAOP
  DISABLE, which the drivers draw as if the stage were off. In the other 19,
  stage 0's ALPHAOP is SELECTARG2 or MODULATE with CURRENT as its second
  argument. The drivers leave that out of the alpha, and rust-dos multiplies
  the diffuse alpha in, as stage 0's operation says.
- COLOROP BLENDDIFFUSEALPHA and BLENDCURRENTALPHA with ALPHAOP DISABLE:
  with blending the branch draws the drivers' pixel (9167) and main
  doesn't (48D2). Without blending the drivers draw 07C0, and rust-dos
  the blend of the two colours, C1E0.

The RGB device draws the same on both builds, and 116 of its 221
combinations are off: it draws the texture factor, of two textures the first
stage only, and SUBTRACT, ADDSIGNED and BLENDCURRENTALPHA with ALPHAOP
DISABLE differently (#5074). Its blended blue is one step higher than on
Windows 98 SE.

The Voodoo Graphics, Voodoo2 and Banshee share the code and have no log
from Windows (#5075).

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d-stage-disable/d3dstage.exe=C:\PRB\D3DSTAGE.EXE' \
        --run 'C:\PRB\D3DSTAGE.EXE' --log 'C:\PRB\D3DSTAGE.TXT' \
        --done done --timeout 700 --out OUT

For the DirectX 7 log, use the image with DirectX 7 and 3dfx's newer
driver. For rust-dos, replace `--image` and `--set` with `--no-86box
--rust-dos PROGRAM --rust-dos-set machine=svga_voodoo3`, and `--out`
with `--rust-dos-out`.
