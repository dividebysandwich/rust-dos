# Lighting a vertex whose normal is no number

Some programs give Direct3D vertices to light that hold something else
where the normal goes. Tarmanian Tactics draws its sprites and characters
from `D3DVERTEX` structures with colours there, FFFFFFFFh among them, or
with FFC00000h three times. As floats these are no numbers.

`nannorm.c` (`NANNORM.EXE`) lights such vertices through
`IDirect3DDevice3`, on the RGB device and on the HAL, with a light of each
type and both structures (`D3DLIGHT`, `D3DLIGHT2`), over an ambient light
and a material that glows red. For each normal, given as the bits of its
three numbers where it isn't a plain one, it writes the diffuse and the
specular colour that `ProcessVertices` (`D3DVOP_LIGHT`) gives a vertex,
and the 5-6-5 pixel in the middle of a quad that `DrawIndexedPrimitive`
drew with that normal. A specular 010101 stands for none.

Build it with `build.sh` and run it with `tools/guest_probe.py`.
`results-voodoo3-win98se-dx7-86box.txt` is from Windows 98 SE (English)
with DirectX 7 on 86Box 6.0, a Voodoo 3 3000 PCI and 3dfx's driver
4.12.01.0666:

    python tools/guest_probe.py --kind windows --image W98SE-DX7-V3.img \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put fixtures/probe-d3d-nan-normals/NANNORM.EXE='C:\NANNORM.EXE' \
        --run 'C:\NANNORM.EXE' --log 'C:\NANNORM.TXT' --done done \
        --out results.txt

## What it shows

- A normal with a number that is none, in any place and of either sign,
  gets the light of no lamp and no highlight: 604040 and a pixel of 6208,
  the ambient light and the glow alone. That is what a normal of 0 0 0 and
  one that faces away give, on both devices, with every type of light and
  both structures, and in `ProcessVertices` as in a draw.
- A normal of 0 0 -infinity, which faces the lamp, makes the diffuse colour
  black, the ambient light and the glow included, and leaves the highlight.
- With a point or a spot light, a quad of 0 infinity -1 or of 0 FF202020h 0
  (about -2 * 10^38) is darker in the middle than the ambient light makes
  it, though a vertex on the lamp's axis has the ambient light.

rust-dos gives other colours for the last two (#5815). No program is known
to have such normals.
