# The colors Direct3D 7's `ProcessVertices` writes (Windows 98 SE)

`pv7.c` puts vertices 5, 15 and 25 deep through `ProcessVertices` into a
`D3DTLVERTEX` buffer filled with a diffuse color of 11223344 and a specular
one of 55667788, for each source format, operation, fog, `LIGHTING`,
`SPECULARENABLE` and flag (1 is `D3DPV_DONOTCOPYDATA`). Linear fog goes from
10 to 20. The source's colors are 80406020 and 40102030, the material's
diffuse color 40808000 and its specular one BF0000FF.

What `results-win98se-86box.txt` shows:

- The specular color's alpha is the vertex fog's factor (FF, 80 and 00)
  while `FOGENABLE` and `FOGVERTEXMODE` are on, lit or not, and with
  `D3DPV_DONOTCOPYDATA` too. Table fog alone writes none, and with both
  on it is written all the same.
- Its red, green and blue are the highlight with `D3DVOP_LIGHT` and
  `SPECULARENABLE` on, else the source's, or 0 from a source without a
  specular color. Without vertex fog a highlight's alpha is that of the
  specular color it is made from: BF, the material's, or 40 from a source
  with a specular color. Without vertex fog or a highlight, the buffer's
  specular color is written only when the source's data is copied.
- `D3DVOP_LIGHT` lights whatever `LIGHTING` says, and writes the diffuse
  color with `D3DPV_DONOTCOPYDATA` too. A source without a normal (142 and
  1C2) is lit too, with none of the light's color.
- A source with an rhw (1C4) is transformed and fogged by its x, y and z as
  one without.
- `D3DVOP_CLIP` (operations 5 and 405) changes none of it for these
  vertices, which are all in view.

`pvmore.c` logs all eight words of five vertices: three in view and off the
axis, one 8 behind the eye and one far to the right at a depth of 12. It
sets each fog mode (1 is `EXP`, 2 `EXP2`, 3 linear), range fog and a view 3
further back, a light 60 degrees off, material powers, a camera in the
world, view and projection matrix, ambient and emissive light,
`SPECULARMATERIALSOURCE`, texture transforms and `ProcessVerticesStrided`,
and reads the clip status after each call. What
`results-more-win98se-86box.txt` shows:

- The vertices are transformed without `D3DVOP_TRANSFORM` too (operations 0,
  4 and 400).
- The fog goes by the vertex's depth in camera space, and with range fog by
  its distance. A camera in the projection matrix doesn't count, and nor
  does the projection's w (`camera`). The depth is taken as it is, so behind
  the eye linear fog gives FF. There `EXP`'s factor passes 1, and its lowest
  byte is kept.
- A material whose power is 0.001 or less gives no highlight on a new
  device, and after one with a higher power that power's highlight. A
  triangle drawn with the material goes by the same power (`drawn`).
- Ambient and emissive light reach a source without a normal too.
- A highlight's alpha is that of its source: the material's, or that of the
  vertex's diffuse (1) or specular color (2) while `COLORVERTEX` is on.
- A source with an rhw goes through the texture matrix, and gets no
  coordinates made for it.
- `ProcessVerticesStrided` writes the same as `ProcessVertices`.
- `D3DVOP_CLIP` sets the clip status, and writes clip coordinates in place
  of the screen position of a vertex out of view: (x + w) / 2,
  (y + w) / 2, z and w.

rust-dos differs in these: it limits `EXP`'s factor to 1, gives no highlight
for a low power whatever came before, and writes the screen position of a
vertex out of view. `D3DVOP_CLIP` doesn't set the clip status there. Windows
also refuses (88760800) to make three coordinates for a buffer with room for
two, where rust-dos writes two.

The run of `pv7.c` made a HAL device and then an RGB device, whose 898 lines
were the same as the HAL's. The file keeps the HAL's. `pvmore.c` does
everything on a HAL device, and the powers, cameras and specular colors
again on an RGB device in system memory, with the same results. Only the
first triangle on the HAL differs: it reads as the fill (FFFF), as the card
hadn't drawn it yet. In a run before it read as the RGB device's (4200).

## Building and running

With OpenWatcom's `binnt64` and `binnt` on `PATH`, `WATCOM` set, and its
`h\nt\directx` in `INCLUDE`:

```sh
wcl386 -bt=nt -l=nt_win -fe=pv7.exe pv7.c "$WATCOM/lib386/nt/directx/dxguid.lib"
```

`pvmore.c` is built in the same way as `pv7more.exe`, and with `-dD3D6` as
`pv6more.exe` for
[probe-d3d6-process-vertices](../probe-d3d6-process-vertices/README.md).
Their logs are `C:\PV7MORE.LOG` and `C:\PV6MORE.LOG`.

The results are from Windows 98 SE with DirectX 7 in 86Box with a Voodoo3,
as `docs/guest-probes.md` describes:

```sh
rust-dos-lock shared --name guest-probe-pv7 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put PV7.EXE='C:\PV7.EXE' --run 'C:\PV7.EXE' \
    --log 'C:\PV7.LOG' --done done \
    --out fixtures/probe-d3d7-process-vertices/results-win98se-86box.txt
```
