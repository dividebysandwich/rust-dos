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
texture selected, and once with a white one modulated. The last line is
a texture whose texels all have the colour key.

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
- With ALPHAOP DISABLE and COLOROP on, the alpha is the diffuse one.
- With two textures, ALPHAOP DISABLE on stage 1 gives the diffuse alpha,
  whatever stage 0's is.
- With two textures and stage 1's ALPHAOP on, the HAL's alpha is what
  stage 1 makes of the two textures' alphas, also with ALPHAOP DISABLE
  on stage 0, and has no diffuse alpha in it. The drivers draw the same
  for SELECTARG2 and MODULATE on stage 0, which ValidateDevice refuses
  (D3DERR_UNSUPPORTEDALPHAOPERATION).
- The texture factor: the newer driver draws it, and validates it. The
  older one and the RGB device draw the diffuse colour and alpha in its
  place. rust-dos draws it.
- Without a texture, the two drivers differ from each other where
  COLOROP is SELECTARG2 and ALPHAOP is SELECTARG1 or MODULATE of the
  missing texture.

## What rust-dos does

`results-rust-dos-main.txt` is from rust-dos d9c010841 with a Voodoo3,
and `results-rust-dos-branch.txt` from the build with the rules above,
both in software (`--deterministic`). On main's HAL, COLOROP DISABLE
with an ALPHAOP that names the texture draws black (0000), the texture's
red times the diffuse green, and ALPHAOP DISABLE blends by the texture's
alpha too. On the branch every pixel on the HAL is within one step of
rounding a channel of one of the two drivers', but for these, which are
as on main and which both drivers' ValidateDevice refuses (#5072):

- two textures with stage 0's ALPHAOP SELECTARG2 or MODULATE and stage
  1's on: rust-dos multiplies the diffuse alpha in;
- COLOROP MODULATE on both stages: rust-dos multiplies the diffuse
  colour in.

The RGB device's blended blue is one step higher on rust-dos, on main
and on the branch.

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
