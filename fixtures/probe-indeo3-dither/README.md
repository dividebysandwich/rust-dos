# How Indeo 3 dithers to 8 bits

Windows 98 SE's Indeo 3 codec, `ir32_32.dll`, writes indexes of its own
palette into an 8-bit output (`fixtures/probe-indeo3-8-bit`). This probe
reads back which index it writes for each pixel, so that
`src/win32/vfw/indeo3.rs` can dither the same way (#3314). A Fork in
the Tale plays its films that way: at their size in its compatibility
video mode, and at twice it in its DirectX mode (#1153).

## The probe

`ir32dith.c` loads `C:\WINDOWS\SYSTEM\IR32_32.DLL` and calls its
DriverProc. It decodes each film three ways, each with a decompressor
of its own: ICM_DECOMPRESS to 24 bits, ICM_DECOMPRESS to 8 bits, and
ICM_DECOMPRESSEX to 8 bits at twice the size. The 8-bit outputs have
the colours ICM_DECOMPRESS_GET_PALETTE gave in their table. The films
are:

- those in `C:\IR32D\IN.BIN`, if it is there: `films.py` writes it from
  an `.iso` of A Fork in the Tale's first disc, with the first 50
  frames of three films of 268 by 172. It holds the game's frames, so
  it stays local.
- 12 key frames of 320 by 240 that the DLL compresses itself, from
  pictures of 8 by 8 cells, each one colour, whose Y, U and V go over a
  grid (U and V from 16 to 240 in steps of 4, five values of Y).

Every picture goes to `C:\IR32D\OUT.BIN`, with the compressed frames of
the second kind, and each call's answer to `C:\IR32D\LOG.TXT`.

`build.sh` builds `IR32DITH.EXE` with Open Watcom (`WATCOM` set to its
folder). `tools/guest_probe.py` ran it on Windows 98 SE in 86Box:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put fixtures/probe-indeo3-dither/IR32DITH.EXE='C:\IR32D\IR32DITH.EXE' \
        --put IN.BIN='C:\IR32D\IN.BIN' --run 'C:\IR32D\IR32DITH.EXE' \
        --log 'C:\IR32D\LOG.TXT' --done done --timeout 2400 \
        --work WORK --keep --out results-win98se-86box.txt

`results-win98se-86box.txt` is the log: every call answered 0. OUT.BIN
is read from the image that `--keep` leaves in WORK, with
`tools/fat_image.py`.

## Reading the output

`planes.rs` decodes the same frames with the `oxideav-indeo` crate that
rust-dos uses, and writes their Y, U and V planes. Build it as the
`main.rs` of a scratch Cargo project that depends on the release that the
root `Cargo.toml` pins, and run it on IN.BIN, and on OUT.BIN with a third
argument for the frames that the DLL compressed. Its 24-bit pictures from
those planes are within 1 per channel of the DLL's for the films.

`check.py` compares the DLL's indexes with the model in `indeo3.rs`,
which it mirrors, and with what rust-dos wrote before, which it mirrors
too: the planes turned into RGB, each channel cut to 4 bits, and the
nearest of the codec's colours to that, without a dither:

    python check.py OUT.BIN FILM-PLANES SYNTHETIC-PLANES

What the DLL does, from these pictures:

- The luma level of a pixel is `16 * ((Y + t) / 16)`, kept to 16..240.
  `t` is one of a 4 by 4 matrix by the output pixel's place, and the
  matrix at twice the size differs from the one at the frame's size.
  At twice the size Y is that of the source pixel the output pixel
  covers, with no interpolation.
- The chroma point is one of 16 (two sets of eight, each with a colour
  at every luma level), and depends only on the 4 by 4 block's U and V
  and the output pixel's place: the synthetic frames show no effect of
  the luma or of the blocks around. `indeo3.rs` takes the point nearest
  to U and V moved by an offset of the place. That gives 98% of the
  films' pixels at half the places, and 65% to 93% at the others, where
  the DLL's choice follows a rule not worked out.
- The matrices are read from the top left pixel of the frame. Every
  frame here is a multiple of 4 high and goes to a bottom-up DIB at its
  top left corner, so the probe can't tell whether the DLL starts them
  at the top row or at the bottom one, or at the frame's corner or the
  DIB's.

Results of `check.py` (level and index: the share of pixels with the
DLL's; diff: the mean difference per channel of the colours averaged
over 4 by 4 pixels):

| Film | Size | Level | Index | Diff | Before: index | Before: diff |
|---|---|---|---|---|---|---|
| A Fork in the Tale, KD (50 frames) | 1x | 0.998 | 0.773 | 3.117 | 0.187 | 8.689 |
| A Fork in the Tale, KD (50 frames) | 2x | 0.998 | 0.773 | 3.164 | 0.195 | 10.129 |
| A Fork in the Tale, CA1 (50 frames) | 1x | 0.998 | 0.965 | 0.489 | 0.423 | 7.076 |
| A Fork in the Tale, CA1 (50 frames) | 2x | 0.998 | 0.965 | 0.493 | 0.472 | 7.014 |
| A Fork in the Tale, ME (50 frames) | 1x | 0.998 | 0.976 | 0.267 | 0.728 | 3.393 |
| A Fork in the Tale, ME (50 frames) | 2x | 0.998 | 0.976 | 0.281 | 0.739 | 3.498 |
| synthetic (12 frames) | 1x | 1.000 | 0.758 | 3.375 | 0.303 | 14.580 |
| synthetic (12 frames) | 2x | 1.000 | 0.758 | 3.411 | 0.304 | 14.706 |
