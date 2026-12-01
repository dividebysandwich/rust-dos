# AVIStreamRead and AVIStreamInfo on Windows 98

This probe was for #2448 and #2454. It asks Windows 98's AVIFIL32 which
sample size it gives an audio stream, and where its reads start.

`aviprb.c` makes five AVI files of made-up sound, one for each case. For
each, it logs some of AVIStreamInfo's values and eight AVIStreamRead
calls. It opens no codec. The MP3 streams have an MP3 format tag, but no
MP3 data. No test checks the results.

It ran once, in one boot, with one file of each kind. The log says
Windows 4.10 build 2222 and AVIFIL32.DLL 4.3.0.1998. The image isn't a
fresh install, and its history is unknown. So the results can't show
that the DLL is the one that came with Windows 98 SE. The log doesn't
name the program that wrote it. The guest's clock was one hour behind
the PC's, so the log's file time was too.

`AVIPRB.EXE` was built with Open Watcom. With the compiler's folder in
`WATCOM`, `buildavi.sh` builds it in the current folder. For this run,
another script built other probes first, and then called it.

## Results

Each file has four chunks of 2940 bytes, an index and a `dwStart` of 0.
Every call that the log has a result for gave 0 (`AVIERR_OK`), and each
read gave as many samples as it asked for. AVIStreamInfo gave the
header's `fccHandler`, scale, rate, `dwStart` and `dwLength`.

| Case | Block align | `dwSampleSize` in the file | From AVIStreamInfo |
|---|---|---|---|
| 1, 16-bit mono PCM | 2 | 0 | 2 |
| 2, the same (control) | 2 | 2 | 2 |
| 3, the same | 2 | 4 | 2 |
| 4, MP3 tag | 1152 | 0 | 1152 |
| 5, MP3 tag | 1 | 0 | 1 |

- **Cases 1 to 3:** samples 0 to 4 start at bytes 0, 2, 4, 6 and 8, and
  sample 1470 at 2940. Two samples from 1469 give 4 bytes from 2938,
  across the end of the first chunk.
- **Case 4:** samples 0 to 4 start at bytes 0, 1152, 2940, 4092 and
  5880. So samples start at the whole blocks of each chunk, and reads of
  one sample skip the 636 bytes left over in the first two chunks.
  Longer reads don't: from sample 1, 2 samples give 2304 bytes and 4
  give 4608, both straight on from 1152.
- **Case 5:** six of the reads give one byte. The log's `place` is only
  the first place that has it, so they don't show where they start. The
  other two do: 4 samples from 1 start at byte 1, and 2 samples from
  2939 at byte 2939, across the end of the first chunk.
- **Past `dwLength`:** it is 4 in cases 4 and 5, and they give data from
  there on: sample 4 in both, and samples 2939 and 2940 in case 5. The
  reads of 4 samples from 1 aren't cut at the length either. In case 4,
  that read ends before the byte where sample 4 starts. No read reaches
  the last sample, so nothing here shows what happens there or after it.

The block rule in `src/win32/vfw` gives the same result, bytes and
samples for all 40 reads, the same starts where the bytes show them, and
the same logged values of AVIStreamInfo. This was worked out by hand
from the code at fd7d6529, and wasn't run: the probe hasn't run in
rust-dos.

## What it doesn't show

It has none of these:

- reads of 0 samples, at the last sample or past it
- AVISTREAMREAD_CONVENIENT, no buffer, or a buffer too small for the read
- a partial block at the end of the data
- empty chunks, chunks smaller than a block (a short last chunk
  included), or chunks of different sizes
- a `dwStart` other than 0, or a file without an index
- AVIStreamFindSample, or the conversions between samples and time

The Windows 11 probes cover some of these
(`tests/win32/data/win11-avi.md` and `fixtures/probe-avi-find-sample/`).
Their results are only for Windows 11.

## Files

`EXPECT-AVI.md` was written before the program was compiled, and is
unchanged. In it, "rust-dos's fix" and what rust-dos gives past the
length are from an older version with plain block-align starts (2304 for
sample 2 in case 4). The current rule is different, and gives what the
log has.

`aviprb.c`, `buildavi.sh` and `EXPECT-AVI.md` are copies of the files
used, unchanged. The original log has CRLF line endings. In `AVIPRB.TXT`,
only those were changed, with `tr -d '\r'`. All files here have LF line
endings. The hashes are SHA-256:

- `aviprb.c`:
  cbe3ac2f01d1fb6b9c086ec9284ba674ba98d920107defeedcd88fbcbd9759fd
- `buildavi.sh`:
  f65d4211ff1d03ba7eff36bbbaba9bc3635474419efdecd34751b9bb2f323e64
- `EXPECT-AVI.md`:
  dad902e89e1bec9d09af94af7e14484719edd432ee75645dfdc5b792ad2ad0e5
- the original log:
  935dc9f324e4b1366ff397ae51cc26f151a7f695467e83f7baa9fd978e19228f
- `AVIPRB.TXT`:
  a23409b5a8d91f692572f4086ae7a628bfa0dc83e7fa803491cd537bb43288c6
