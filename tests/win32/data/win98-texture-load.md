# Load between textures of different sizes on Windows 98 SE

`win98-texture-load.c` calls IDirect3DTexture's and IDirect3DTexture2's
Load between A1R5G5B5 textures whose sizes or numbers of levels differ,
and writes Load's result and some of the destination's pixels.
`win98-texture-load.txt` has what it wrote on Windows 98 SE booted in
rust-dos (an S3 card), with LF line endings. The display driver gave
no textures in video memory (DDERR_NOTEXTUREHW), so only the system
memory cases ran. No test reads these files. The tests
`load_stretches_a_smaller_texture_over_a_larger_one`,
`load_shrinks_a_larger_texture_into_a_smaller_one` and
`load_into_fewer_levels_copies_them_and_fails` in
`tests/win32/win32_ddraw_tests.rs` check the same behaviour.

What the results show:

- Load stretches the source over the destination when their sizes
  differ, taking for each of the destination's pixels the source's
  pixel under its middle: 32x32 into 64x64 doubles each pixel, 64x64
  into 32x32 takes every second pixel from the second on, and 32x32 into
  64x32 doubles them across only.
- Between mipmaps it goes level by level, each level stretched: a 64x64
  mipmap of two levels into a 128x128 one of two leaves both levels
  stretched.
- A mipmap of two levels into a mipmap of one level copies the top
  level and returns DDERR_NOTFOUND (887600FF). No case loads a mipmap
  into a texture made without DDSCAPS_MIPMAP.
- Both interfaces behave the same.

`win98-texture-load-expected.md` has what was expected, as it was
written before the program was compiled or run.

Build the program with Open Watcom:
`wcl386 -bt=nt -l=nt_win -fe=TEXLOAD.EXE win98-texture-load.c ddraw.lib`.
