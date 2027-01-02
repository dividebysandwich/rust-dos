# Lighting a vertex whose normal is no number

Some programs give Direct3D vertices to light that hold something else
where the normal goes. Tarmanian Tactics draws its sprites and characters
from `D3DVERTEX` structures that hold FFC00000h three times there, or 0,
FFFFFFFFh and 0. As floats these are no numbers.

`nannorm.c` (`NANNORM.EXE`) lights such vertices on the RGB device and on
the HAL, over an ambient light and a material that glows red:

- through `IDirect3DDevice3`, with a light of each type and both
  structures (`D3DLIGHT`, `D3DLIGHT2`). Windows refuses `D3DLIGHT2` with
  type 5 (`D3DLIGHT_GLSPOT`), so the light before it is still set there;
- through `IDirect3DDevice2`, which Tarmanian Tactics uses, with point,
  spot and directional lights;
- through `IDirect3DDevice7`, with those three types, a light that has a
  green ambient colour of its own, and `NORMALIZENORMALS` off and on.

For each normal, given as the bits of its three numbers where it isn't a
plain one, it writes the 5-6-5 pixel in the middle of a quad that
`DrawIndexedPrimitive` drew with that normal. Before it, for the devices
with vertex buffers, it writes the diffuse and the specular colour that
`ProcessVertices` (`D3DVOP_LIGHT`) gives a vertex. A specular 010101 from
`IDirect3DDevice3` stands for none.

Build it with `build.sh` and run it with `tools/guest_probe.py`.
`results-voodoo3-win98se-dx7-86box.txt` is from Windows 98 SE (English)
with DirectX 7 on 86Box 6.0, a Pentium II at 350 MHz, a Voodoo 3 3000 PCI
and 3dfx's driver 4.12.01.0666:

    python tools/guest_probe.py --kind windows --image W98SE-DX7-V3.img \
        --set Video.gfxcard=voodoo3_3k_pci \
        --put fixtures/probe-d3d-nan-normals/NANNORM.EXE='C:\NANNORM.EXE' \
        --run 'C:\NANNORM.EXE' --log 'C:\NANNORM.TXT' --done done \
        --out results.txt

## What it shows

All of it is from a processor without SSE and with one light and no
transforms. 86Box has no Pentium III to run it on.

- `IDirect3DDevice2` and `IDirect3DDevice3` give a normal with a number
  that is none the light of no lamp and no highlight: a pixel of 6208, and
  604040 from `IDirect3DDevice3`'s `ProcessVertices`, the ambient light and
  the glow alone. That is what a normal of 0 0 0 and one that faces away
  give, with every light listed above and on both devices. The number can
  be in any place and have either sign.
- `IDirect3DDevice7` does the same where the number has its sign bit set,
  as the game's have: 606040, with the light's own ambient colour. Without
  that bit (7FC00000h, 7FFFFFFFh, 7F800001h) the diffuse colour is black,
  the ambient light and the glow included, and the highlight is there.
  `NORMALIZENORMALS` changes neither.
- A normal of 0 0 -infinity, which faces the lamp, makes the diffuse colour
  black and leaves the highlight on all three, but for `IDirect3DDevice7`
  with `NORMALIZENORMALS`, which gives it no light.
- With a point or a spot light, a quad of 0 infinity -1 or of 0 FF202020h 0
  (about -2 * 10^38) can be darker in the middle than the ambient light
  makes it, though a vertex on the lamp's axis has the ambient light.

rust-dos differs in three of these (#5815): it gives the ambient light where
Windows gives black for Direct3D 7's numbers without the sign bit and for 0
0 -infinity, and it doesn't darken the quads of the last point. None of the
programs looked at has such normals.
