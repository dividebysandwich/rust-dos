# aviprobe3.py: cases, predictions and meanings (written before the run)

Windows 11's AVIFIL32 only. Windows 98's is unverified, and may differ.
The files hold made-up sound. Their tags and sizes are those of PCM and
MP3, but the data isn't. No codec is opened.

## Cases

For block align 4 (PCM tag) and 1152 (MP3 tag), six sets of chunks:
- control: one block a chunk, nothing left over
- whole: more than one block a chunk, nothing left over
- leftover: 14 (3 blocks + 2 bytes) or 2940 (2 blocks + 636 bytes)
- small: every chunk is smaller than a block (3 of 4 bytes, 417 of 1152)
- mixed: chunks smaller than, as big as and bigger than a block
- short last: whole blocks, then a last chunk smaller than a block

Each has `dwSampleSize` 0, the block align, and 1. For each of those,
`dwLength` is the number of chunks, all the bytes / (`dwSampleSize`, or
the block align if it is 0), and 2, without repeats. Nothing has a start
other than 0 (#2475).

Reads: at every start from 0 to 2 past the most samples that W, U, S or
one a chunk would give, and at `dwLength` - 1, `dwLength` and
`dwLength` + 1. At each: 1, 3, 1000 and 0 samples and CONVENIENT into
64 KiB; 1 sample and CONVENIENT into one byte less than a block; 3
samples and CONVENIENT into 2 blocks + 1 byte; 3 samples and CONVENIENT
with no buffer. Each line has the return code, bytes and samples, and
which bytes of the sound came back. Each file also has AVIStreamInfo,
AVIStreamLength and TimeToSample(1000).

With `dwSampleSize` 1 and sample size 1, the starts don't reach every
byte, and one byte can't show its place. Such a result is OPEN.

## Predictions

1. AVIStreamInfo gives the block align as the sample size in all cases.
   AVIStreamLength is `dwLength`. (The earlier probe saw both, but not
   with `dwSampleSize` set to the block align or to 1.)
2. control and whole: W, U and S agree, and each read starts there.
3. leftover with `dwSampleSize` 0 (1152): W, as before. No prediction for
   `dwSampleSize` 1 or the block align, or for align 4 with PCM.
4. small, mixed and short last: NO prediction. If W holds, small has no
   data at all. If U holds, each small chunk is one sample.
5. Reads past a short `dwLength` (2 or the number of chunks): data for
   `dwSampleSize` 0 in control, whole and leftover, as before. No
   prediction for the others.
6. CONVENIENT from start 0 gives the first chunk's whole blocks in
   control, whole and leftover with `dwSampleSize` 0. No prediction for
   other starts, sets or buffers. 0 samples: the same as CONVENIENT.
7. 3 samples in leftover run straight on through the leftover bytes. No
   prediction for small and mixed, or for the partial buffers.

## What each result would mean

- **Starts, for each `dwSampleSize` and set:** the rule has to give the
  measured start of EVERY readable sample, in both aligns. One mismatch,
  a timeout, a crash or a case that wasn't run leaves the rule OPEN for
  that kind of stream.
  - Only W fits (including no data for small): `locate` counts whole
    blocks. But if small has no data on Windows 11 and main plays it, NO
    sound may be lost: the code doesn't follow Windows 11 there without
    main's decision.
  - Only U fits: each chunk's blocks rounded up, with what a read gives
    of the last, partial one as measured.
  - Only S fits: no change to `locate`.
  - None fits, or it depends on the tag or align: OPEN. Tell main.
- **`dwSampleSize` = block align, and 1:** starts and lengths stay main's
  unless the results for that value show something else. If reads past
  `dwLength` give data for the block align too, `read_length` stays for
  it, and the results say why. If they don't, it goes back to `dwLength`.
  The same goes for 1. If main's can't be kept where the size changes,
  say exactly why.
- **Last readable sample:** what `read_length` has to allow. It must fit
  the rule for the starts, or it is OPEN.
- **More samples a read:** bytes in one run mean that a read goes straight
  on. Anything else is a rule of its own, OPEN until it fits every case.
- **CONVENIENT, and partial buffers:** fixed here only if one simple rule
  fits every start and set for `dwSampleSize` 0. Otherwise a low-priority
  issue with what Windows 11 does.
- **0 samples:** main has this difference. Fixed here only if the
  CONVENIENT fix covers it too.
- **AVIStreamLength other than `dwLength`,** or a TimeToSample that
  `dwLength`, `dwScale` and `dwRate` don't explain: it contradicts the
  plan. Tell main before any code.
- **MORE WRITTEN** (bytes written past the count given): a finding to
  report. No rule comes from it.
