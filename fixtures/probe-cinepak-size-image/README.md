# How far Cinepak reads a frame: biSizeImage or its own length

Star Trek: Generations plays its films by calling ICDecompress itself,
with one input format for all of a film's frames. That format's
biSizeImage is 15796, and the key frames are longer: up to 52888 bytes
in the intro (#3771). The question was whether Windows 98 SE's Cinepak
codec, `iccvid.dll`, reads a frame only as far as biSizeImage, or to
the 24-bit length in the frame's own header (its bytes 1 to 3).

`cvidsize.c` compresses a 640x320 picture of noise with Cinepak
(ICCompress), or reads the frame from `C:\CVID\FRAME.BIN` when that file
is there. It then decompresses the frame to 24 bits three times, each
with a decompressor opened for the case, so that no picture is left
from the case before:

1. with biSizeImage a quarter of the frame's length;
2. with biSizeImage 0;
3. with biSizeImage the frame's length.

It logs each call's answer and a checksum of the picture, whose buffer
is filled with 55h before. The log is `C:\CVID\LOG.TXT`. When it
compressed the frame itself, it writes the frame to `C:\CVID\FRAME.BIN`.

`build.sh` builds `CVIDSIZE.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box as
`C:\CVID\CVIDSIZE.EXE`. A first run compressed the frame with the
system's codec, and the run whose log is `results-win98se-86box.txt`
read that frame back from `FRAME.BIN`, as the runs on rust-dos did
(`--no-86box --rust-dos`): rust-dos has no Cinepak compressor. The frame
is the codec's output and isn't kept here.

What Windows 98 SE's `iccvid.dll` does:

- Every call answers ICERR_OK (0), with any of the three sizes.
- The picture is the same for all three: the codec reads the frame to
  its own length, whatever biSizeImage says, and 0 doesn't stop it.

On rust-dos, main (6e0e7a8fb) gives a different picture for a quarter
of the length: it reads the frame only to biSizeImage, so the strips
after that point are left undecoded. The branch gives the same picture
for all three.

The checksums of rust-dos's pictures differ from `iccvid.dll`'s for
all three sizes. That is a difference in how the two decode the same
frame, which this probe doesn't separate further.
