# The colors Direct3D 6's `ProcessVertices` writes (Windows 98 SE)

`pv6.c` does with `IDirect3DDevice3` what
[probe-d3d7-process-vertices](../probe-d3d7-process-vertices/README.md)
does with Direct3D 7: vertices 5, 15 and 25 deep go into a `D3DTLVERTEX`
buffer filled with 11223344 and 55667788, for each source format,
`FOGENABLE` (fog), `D3DLIGHTSTATE_FOGMODE` (mode), operation,
`D3DLIGHTSTATE_MATERIAL` with a handle or 0, `SPECULARENABLE` and flag (1 is
`D3DPV_DONOTCOPYDATA`).

What `results-win98se-86box.txt` shows:

- Both colors are written with `D3DPV_DONOTCOPYDATA` too.
- With `D3DVOP_LIGHT` and a material, the diffuse color is the lit one. The
  specular one's red, green and blue are the highlight with
  `SPECULARENABLE` on, else 010101 even where the source has a specular
  color, and its alpha is 0.
- Otherwise the source's colors are written, or FFFFFFFE and 00010101 where
  it has none.
- With fog and mode both on, the specular color's alpha is the fog's factor
  (FF, 80 and 00), lit or not.
- A source with an rhw (1C4) is taken as one without, so its rhw is read as
  the diffuse color and its diffuse color as the specular one.
- A source without a normal (1C4, 142 and 1C2) is lit all the same: the
  diffuse color's red, green and blue are 0, and the specular color is
  010101 with `SPECULARENABLE` on too.

`results-more-win98se-86box.txt` is the log of
[pvmore.c](../probe-d3d7-process-vertices/pvmore.c), built with `-dD3D6`. It
differs from Direct3D 7's in these:

- Every fog mode gives linear fog. Table fog on too changes nothing.
- The specular color of a lit vertex is 010101 where no light reaches it or
  its power is too low, whatever the material's color. Where a light does,
  it is 0 if the specular color it is lit with is black: the vertex's own,
  or the material's from a source without one. The light's own alpha doesn't
  matter.
- A material whose power is 0.001 or less gives no highlight, whatever came
  before, and nor does one in a triangle drawn with it (`drawn`).
- The texture coordinates are written with `D3DPV_DONOTCOPYDATA` too.
- The texture coordinates are those of the source, whatever the stages'
  `TEXCOORDINDEX` and `TEXTURETRANSFORMFLAGS` say.
- State 137, Direct3D 7's `LIGHTING`, doesn't matter.

rust-dos writes 0 for a black specular color also where no light reaches the
vertex. With a camera in the projection matrix (`camera: projection`),
Windows moves the vertices in front of the eye to the left and down from
where they are with the same camera in the world or view matrix. rust-dos
puts them in the same place for all three. A vertex out of view and the clip
status differ as they do for Direct3D 7.

The run of `pv6.c` made a HAL device and then an RGB device, whose 448 lines
were the same as the HAL's. The file keeps the HAL's.

`pv6.c` is built and run as `pv7.c` is, and the machine was the same:
Windows 98 SE with DirectX 7 in 86Box with a Voodoo3.
