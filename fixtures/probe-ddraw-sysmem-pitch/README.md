# The pitch DirectDraw gives a surface

Cabela's Big Game Hunter 4 makes a system-memory offscreen surface for
each of its sprites, draws the sprite's bitmap on it with GDI, locks it
and copies `lPitch` times the height into a buffer of its own. It reads
that buffer with rows of the width in bytes rounded up to 8. Where the
built-in DirectDraw rounded rows up to 4 bytes, a sprite whose rows
don't end on an 8-byte boundary, such as one 350 pixels wide at 16 bits,
came out sheared, and the hunting map showed its scenery in shifted
bands (#4127). This probe asks what pitch DirectDraw on Windows 98 SE
gives.

`ddpitch.c` logs the DirectX version and the desktop's depth. Then, in
a normal (windowed) cooperative level, it makes surfaces 4 rows high
for each of 8, 16, 24 and 32 bits a pixel and 16 widths from 1 to 350
pixels: offscreen plain surfaces in system memory and in video memory,
and textures in system memory and in video memory. It locks each one
and logs the pitch Lock gives, the row's bytes and where the pixels
start. Last come a 16-bit mipmapped texture of three levels in system
and in video memory, and a 16-bit z-buffer in video memory, for each
width. The log is `C:\PRB\DDPITCH.TXT`.

`build.cmd` builds `DDPITCH.EXE` with Visual Studio 2019's compiler in
an x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `../probe-kernel32-win98/subsys.py`. The
build that ran had the XXH3-128 28fe75883c969c47a24abae866214146.

## The run

Windows 98 SE in 86Box on `tools/guest_probe.py`'s standard machine,
an S3 ViRGE. The log's first lines give DirectX 4.06.03.0518 (DirectX
6.1) and a desktop of 8 bits a pixel.

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put ddpitch.exe='C:\PRB\DDPITCH.EXE' --run 'C:\PRB\DDPITCH.EXE' \
    --log 'C:\PRB\DDPITCH.TXT' --done done
```

## Results

`results-win98se-86box.txt`:

- In system memory, offscreen plain surfaces and textures alike, every
  depth and width gets the row's bytes rounded up to a multiple of 8:
  704 for 350 pixels of 16 bits, 8 for 1 to 7 pixels of 8 bits, 1056
  for 350 pixels of 24 bits. The pixels start on an 8-byte boundary.
- A mipmapped texture was made only 4 pixels wide (the others, 4 rows
  high and of other widths, fail with E_INVALIDARG). In system memory
  its levels of 4, 2 and 1 pixels all have a pitch of 8.
- In video memory, offscreen plain surfaces of 8 bits, the desktop's
  depth, get the same pitches as in system memory. Those of other depths
  fail with DDERR_INVALIDPIXELFORMAT (88760091h). Textures fail with
  DDERR_NOTEXTUREHW (8876014Ah) and z-buffers with DDERR_NOZBUFFERHW
  (88760154h): the ViRGE's driver has no Direct3D.

The built-in DirectDraw now rounds the pitch it chooses up to 8 bytes
too, except for a texture in a 3dfx card's memory: the Voodoo device's
texture memory, or a Banshee's or Voodoo3's video memory. This probe
can't make one, so what 3dfx's driver gives there is unknown (#4145);
such a texture keeps rows of a multiple of 4, as before, which the
built-in Banshee HAL samples where it is. A system memory surface whose
caps don't say what it is gets rows of a multiple of 4 on Windows and in
rust-dos (`fixtures/probe-ddraw-text-surface`). A pitch the program gives
(DDSD_PITCH) still only has to be a multiple of 4, as before.
