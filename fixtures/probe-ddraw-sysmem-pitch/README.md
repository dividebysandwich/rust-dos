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

`ddpitch.c` makes, in a normal (windowed) cooperative level, an
offscreen surface 4 rows high for each of 8, 16, 24 and 32 bits a pixel
and widths from 1 to 350 pixels, first in system memory and then in
video memory, locks it, and logs the pitch Lock gives, the row's bytes
and where the pixels start. The log is `C:\PRB\DDPITCH.TXT`.

`build.cmd` builds `DDPITCH.EXE` with Visual Studio 2019's compiler in
an x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `../probe-kernel32-win98/subsys.py`. The
build that ran had the XXH3-128 494adfd77fe15df8ab306189b986b405.

## The run

Windows 98 SE in 86Box on `tools/guest_probe.py`'s standard machine (an
S3 ViRGE with a desktop of 8 bits a pixel):

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put ddpitch.exe='C:\PRB\DDPITCH.EXE' --run 'C:\PRB\DDPITCH.EXE' \
    --log 'C:\PRB\DDPITCH.TXT' --done done
```

## Results

`results-win98se-86box.txt`:

- In system memory, every depth and width gets the row's bytes rounded
  up to a multiple of 8: 704 for 350 pixels of 16 bits, 8 for 1 to 7
  pixels of 8 bits, 1056 for 350 pixels of 24 bits. The pixels start on
  an 8-byte boundary.
- In video memory, the 8-bit surfaces, of the desktop's depth, get the
  same pitches. Those of other depths fail with DDERR_INVALIDPIXELFORMAT
  (88760091h) on this card.

The built-in DirectDraw now rounds the pitch it chooses up to 8 bytes
too, except for a texture in a 3dfx card's memory: the Voodoo device's
texture memory, or a Banshee's or Voodoo3's video memory. The probe
doesn't show what 3dfx's driver does, and such a texture keeps rows of
a multiple of 4, as before, which a Banshee samples where it is. A
pitch the program gives (DDSD_PITCH) still only has to be a multiple
of 4, as before.
