# The colour of a D3DFMT_A8 texel

This probe is for #3156. The Sims 2 draws the shadows under the trees
and houses of its neighborhood view with textures of format
`D3DFMT_A8` and takes their colour as they are (`textureBlend
select(texture) multiply(texture colorScalar)` in its material
definitions, blended by the source alpha). The ToadForce read an `A8`
texel as white with its alpha, so the shadows came out as light round
patches. The probe asks real Direct3D 9 what colour such a texel has.

`a8.c` makes a HAL device on a hidden 64x64 window, a 4x4 `A8` texture
whose texels are all 80h, and draws a quad of pre-transformed vertices
with it over a target cleared to grey (808080h), three times:

- `select`: `COLOROP` and `ALPHAOP` `SELECTARG1` with the texture, no
  blending. The pixel is the texel's colour.
- `blend`: the same with `SRCALPHA` and `INVSRCALPHA` blending, as the
  game's shadows are drawn: the texel's colour over the grey by its
  alpha.
- `alpha`: the colour from the white diffuse colour and the alpha from
  the texture, blended the same way, which shows the texture's alpha
  alone.

It prints the adapter, whether the format is supported, and the pixel
at the quad's centre after each draw. With MSVC (x64):

```
cl /nologo /O1 a8.c d3d9.lib user32.lib
```

## On Windows

`results-windows11.txt` is its output on Windows 11 (build 26300) with
an NVIDIA GeForce RTX 4080 and the driver's Direct3D 9.

- `select` gives 000000h: the texel's colour is black.
- `blend` gives 404040h: black at an alpha of 80h over 808080h.
- `alpha` gives C0C0C0h: white at the same alpha, so the alpha is 80h.

So an `A8` texel is black with its alpha. Direct3D 10 gives
`D3DFMT_A8` the format `DXGI_FORMAT_A8_UNORM`, which reads as black
too, and Wine's Direct3D reads it as (0, 0, 0, alpha).

## In rust-dos

The ToadForce's software renderer and its OpenGL renderer both decode
texels with `raster::texel::decode`, which gives an `A8` texel as
black with its alpha. Its unit test checks that.
