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
- A material with a power of 0 has the whole highlight.
- `D3DVOP_LIGHT` lights whatever `LIGHTING` says, and writes the diffuse
  color with `D3DPV_DONOTCOPYDATA` too. A source without a normal (142 and
  1C2) is lit too, with none of the light's color.
- A source with an rhw (1C4) is transformed and fogged by its x, y and z as
  one without.
- `D3DVOP_CLIP` (operations 5 and 405) changes none of it.

The run made a HAL device and then an RGB device, whose 898 lines were the
same as the HAL's. The file keeps the HAL's.

## Building and running

With OpenWatcom's `binnt64` and `binnt` on `PATH`, `WATCOM` set, and its
`h\nt\directx` in `INCLUDE`:

```sh
wcl386 -bt=nt -l=nt_win -fe=pv7.exe pv7.c "$WATCOM/lib386/nt/directx/dxguid.lib"
```

The results are from Windows 98 SE with DirectX 7 in 86Box with a Voodoo3,
as `docs/guest-probes.md` describes:

```sh
rust-dos-lock shared --name guest-probe-pv7 -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put PV7.EXE='C:\PV7.EXE' --run 'C:\PV7.EXE' \
    --log 'C:\PV7.LOG' --done done \
    --out fixtures/probe-d3d7-process-vertices/results-win98se-86box.txt
```
