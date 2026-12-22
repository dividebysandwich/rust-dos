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

## Results

`results-win98se-dx61-v3-86box.txt` is from Windows 98 SE in 86Box with
its own DirectX 6.1, a Voodoo 3 3000 PCI and 3dfx's driver 4.11.01.1151.

- **With COLOROP DISABLE the whole stage is off**, on both devices: the
  pixel has the diffuse colour (07E0), and blends by the diffuse alpha
  (0607 on the HAL, 05E7 on the RGB device), whatever ALPHAOP says and
  whether a texture is bound or not.
- With ALPHAOP DISABLE and COLOROP on, the alpha is the diffuse one.

`results-rust-dos-main.txt` is from rust-dos 407b0836c with a Voodoo3,
and `results-rust-dos-branch.txt` from the build with the rule above. On
main's HAL, COLOROP DISABLE with an ALPHAOP that names the texture draws
black (0000), the texture's red times the diffuse green, and ALPHAOP
DISABLE blends by the texture's alpha too. The branch's HAL draws what
98 SE's does, but for the last bit of a blended blue in three lines.

Two differences are the same on main and on the branch:

- On 98 SE both devices draw the diffuse colour and alpha where ARG1 is
  the texture factor and the operation uses it. rust-dos draws the
  factor.
- The RGB device's blended blue is one step higher on rust-dos.

## Running it

`build.cmd` builds it with Visual Studio 2019's compiler in an x86
developer command prompt, without the C runtime. From the repository's
root, with the images that `docs/real-behaviour.md` describes:

    python tools/guest_probe.py --kind windows --image IMAGE \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put 'fixtures/probe-d3d-stage-disable/d3dstage.exe=C:\PRB\D3DSTAGE.EXE' \
        --run 'C:\PRB\D3DSTAGE.EXE' --log 'C:\PRB\D3DSTAGE.TXT' \
        --done done --timeout 700 --out OUT
