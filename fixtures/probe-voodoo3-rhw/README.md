# D3D6 reciprocal W and viewport cuts

This probe uses a Direct3D HAL on Windows 98 SE with DirectX 6.1 and the
3dfx Voodoo3 1.15.1 driver (4.11.1.1151), on the Voodoo3 3000 PCI in
86Box. The output is in `results-win98se.txt`. It is evidence for this
driver and emulated board, not a measurement of a physical board.

From the x86 Visual Studio developer prompt, build with `build.cmd`.
The release tested here had XXH3-128 `9a3a1d839677d743c4a80e3bbccd0fcc`.
Use a fresh private copy of that installed system, with the working
Direct3D HAL. From the repository root:

```sh
rust-dos-lock shared --name v3-rhw -- python tools/guest_probe.py \
  --kind windows --image "$image" --86box "$box" \
  --set Video.gfxcard=voodoo3_3k_pci \
  --put 'fixtures/probe-voodoo3-rhw/rhw.exe=C:\RHW.EXE' \
  --run 'C:\RHW.EXE' --log 'C:\RHW\RHW.TXT' --done done \
  --work "$work" --out "$out" --timeout 145
```

For built-in Windows, mount a writable private folder containing just
`RHW.EXE` as C, using `svga_voodoo3`, `renderer=software`, `pentium_ii`,
128 MB, Windows 98 SE and a 16-bit desktop. Run `C:\RHW.EXE` with
`--deterministic --cycles 150000 --start-time "2000-09-01 12:00:00"`, then
compare the draw results in `C:\RHW\RHW.TXT` up to `done`. The driver
identification and enumerated device capabilities in the header will
differ.

From the repository root, `check.py` automates this comparison with
`results-win98se.txt`. Give it a new private folder each time:

```sh
rust-dos-lock shared --name v3-sw -- python fixtures/probe-voodoo3-rhw/check.py \
  --exe "$exe" --probe "$probe" "$work/sw"
rust-dos-lock shared --name v3-gl -- python fixtures/probe-voodoo3-rhw/check.py \
  --exe "$exe" --probe "$probe" --opengl "$work/gl"
```

Use the same probe EXE for both. The OpenGL control starts from
power-on, at the same cycles and scale one. It verifies the active
renderer and nonzero triangle count. There is no input or sampling
by the host. The probe reads back each strip itself. The control runs
without `--deterministic`. The script fails if a textured point sample
with perspective off differs from the driver or if binding an
unused texture changes the diffuse strip. It reports all differences
in the other combinations too. See #4852 for the enabled high-RHW
cases and #4873 for differences with linear filtering.

The test draws textured strips on a 64 by 64 RGB565 surface with Z16.
Each row reports the draw's HRESULT and the locked pixels at
(16,16), (48,16), (16,48), (48,48), after allowing the card to settle.
The 256-square A1R5G5B5 texture encodes the column in red and green
in its upper half, and the row in its lower half.
Read point samples as the high byte of the RGB565 pixel. Linear
filtering also mixes neighboring columns.

- The full-width strip spans texture columns 160 through 224. With
  perspective off the two sampled columns stay 176 and 208, even at
  reciprocal W 2617.5 (`high`) and with 1 on the left and 4 on the
  right (`varying`). The `depth` case draws a farther strip over that
  varying one. Its constant coordinate must not replace the first.
- With perspective on, the varying strip samples 196 and 219. The
  high and additional `rhw` rows also test reciprocal precision (#4852).
  This is separate from ignoring the disabled state (#4849).
- `execute` submits the same varying strip through a Direct3D 1
  execute buffer. The buffer sets the requested perspective state
  after the device was set to the opposite value. All four filter
  and perspective combinations match `varying` on the driver.
- The off-screen strips span columns 0 through 256. With perspective
  off, `right128` (x from 0 to 128 and RHW from 1 to 4) samples 51
  and 153. The cut at x=64 gives u=0.8, then sampling is affine
  between 0 and 0.8. Scissoring after affine interpolation over the
  original strip would give 32 and 96. `left64` tests the opposite
  edge. The `cut` strip starts at x=-4096. Its samples do not locate
  the guard band. With point filtering and perspective disabled,
  the driver returns a01f and e01f.
- `execute128` submits the same strip as `right128` via a Direct3D 1
  execute buffer. With perspective off the driver samples 32 and 96,
  keeping the original extent. With perspective on, both interfaces
  agree. The controls below separate the submission and blend modes.
- For the affine point check, `diffuseBound` selects diffuse color
  from argument 1 and diffuse alpha from argument 2, with the texture
  in both unused inputs. `diffuseUnbound` unbinds that texture. Both
  read back 3186 and 9cd3 on the driver. Both read back 18e3 and
  5aeb on main. The unchanged untextured difference is #4893.
  This checks visible colors only, not internal geometry cuts.
- The `projected` and `projected128` strips use lit XYZ vertices. The
  projection matrix sets clip W to Z, with Z from 4 on the left to 1
  on the right. Their results match the pretransformed `varying` and
  `right128` strips at both settings with both texture filters.
- The `fog` and `fogFlat` strips interpolate vertex fog from clear
  on the left to blue on the right, with varying and constant RHW.
  They match with texture perspective off. With it on, varying RHW
  changes the sampled texture, while the fog still varies across it.
- `flat153` and `flat217` put the whole strip at texture columns 153.6
  and 217.6 respectively. Even with RHW fixed at one and no clipping,
  linear filtering on the driver gives 991f and d91f. On rust-dos
  these samples are 993f and d93f for either perspective setting.
  This accounts for a one-step green difference at these fractional
  positions in `left64`, `right128` and `projected128` too.

## Submission and viewport controls

The final point-filter series pairs DECAL (`Dec`) with MODULATE
(`Mod`) on the same geometry. In each pair both blends agree. The
`wide` strip extends to x=128 in the 64 by 64 target. The `insetX` and
`insetY` strips cover the target with a gradient in the named direction,
but the viewport starts at (8, 8) and measures 48 by 48. Both axes thus
cross both viewport edges. Read the texture columns at 16 and 48:

| Submission with perspective off | wide | inset X and Y |
| --- | --- | --- |
| Device3 DrawPrimitive or DrawIndexedPrimitive | 51, 153 | 118, 221 |
| Device3 DrawPrimitive with DONOTCLIP or DrawPrimitiveVB | 32, 96 | 64, 192 |
| Device1 execute buffer with COPY | 32, 96 | 64, 192 |
| Device1 execute buffer with TRANSFORM | 51, 153 | untested |

For the wide DECAL strip, indexed TL vertex buffers also give 32 and
96. XYZ vertex buffers with prelit colors, vertex buffers processed
with TRANSFORM and CLIP, and execute TRANSFORMLIGHT give 51 and 153.
XYZ uses the projection of `projected128`. These comparisons distinguish
the viewport cut on this strip. They do not measure the outer limit
of the guard band.

`depthW` draws a strip with RHW from 0.25 to 1, then another at 0.625
that has a higher Z throughout. With W buffering, the second strip
wins on the left (401f) and the first on the right (d01f off, db1f on).
`tableFog` uses that first RHW gradient with linear blue fog from 1.25
to 2. The left sample is blue (001f), the right partly fogged (c81f
off, d2ff on). The two sides distinguish varying card W from a
constant W of one even when the texture itself is sampled affinely.

## Texture rows and public counts

With the inset viewport and point filtering, `insetV` varies V from 0.5
to 1 down the strip. With perspective off, the driver samples rows 187
and 238. Execute COPY gives 160 and 224. With W depth the second strip
wins on top (a01f), the first below (ee3f). With table fog the samples
are 001f and e5df. The same texture holds both gradients so these
comparisons need no texture update.

`outsideV` shifts the entire strip 80 pixels right. The driver returns
E_NOTIMPL from GetStats before and after each draw. The script checks
Rust-DOS's existing behavior separately. Both strips add two triangles
and four vertices even though the second leaves the target blank.
These are guest counters, independent of how many triangles the
rasterizer receives. When GetStats succeeds, the probe also submits
a clockwise triangle at (56,16), (60,16), (60,24) with clockwise
culling. Only one corner touches the viewport. Rust-DOS should count
three vertices and no triangles, just as before the viewport cut.
