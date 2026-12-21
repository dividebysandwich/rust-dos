# D3D6 reciprocal W and viewport cuts

This probe uses a Direct3D HAL on Windows 98 SE with DirectX 6.1 and the
3dfx Voodoo3 1.15.1 driver (4.11.1.1151), on the Voodoo3 3000 PCI in
86Box. The output is in `results-win98se.txt`. It is evidence for this
driver and emulated board, not a measurement of a physical board.

From the x86 Visual Studio developer prompt, build with `build.cmd`.
The release tested here had XXH3-128 `654c6e9f3d616bad009d3837b4626af9`.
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
`RHW.EXE` as C, using `svga_voodoo3`, `pentium_ii`, 128 MB, Windows 98 SE
and a 16-bit desktop. Run `C:\RHW.EXE` with `--deterministic --cycles 150000
--start-time "2000-09-01 12:00:00"`, then compare the draw results in
`C:\RHW\RHW.TXT` up to `done`. The driver identification and enumerated
device capabilities in the header will differ.

The test draws textured strips on a 64 by 64 RGB565 surface with Z16.
Each row reports DrawPrimitive's HRESULT and the locked pixels at
(16,16), (48,16), (16,48), (48,48), after allowing the card to settle.
The 256-square A1R5G5B5 texture encodes the column in red and green.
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
- The off-screen strips span columns 0 through 256. With perspective
  off, `right128` (x from 0 to 128 and RHW from 1 to 4) samples 51
  and 153. The cut at x=64 gives u=0.8, then sampling is affine
  between 0 and 0.8. Scissoring after affine interpolation over the
  original strip would give 32 and 96. `left64` tests the opposite
  edge and `cut` extends past the card's guard band.
- The `projected` and `projected128` strips use lit XYZ vertices. The
  projection matrix sets clip W to Z, with Z from 4 on the left to 1
  on the right. Their results match the pretransformed `varying` and
  `right128` strips at both settings with both texture filters.
