# AVI probe on Windows 98 SE: what each result means

Written before any compile and any run. For #2448 and its pull request,
#2454, whose fix is that an audio stream's sample size is its format's
block align (`nBlockAlign`), whatever dwSampleSize its header has.

## Before the run

- Start `AVIPRB.EXE` once, in Windows 98 SE, from the private copy of
  the image. It has no window. It ends by itself, with exit code 0, and
  1 (no log), 2 (no AVIFIL32.DLL) or 3 (a function is missing) for the
  errors.
- It writes 5 files to `C:\AVIPRB` and appends to `D:\AVIPRB.TXT`, or to
  `C:\AVIPRB.TXT` if it can't open the first. The files hold no game
  data. It needs no network.
- A log without a last line of `== end` means that it didn't end
  normally. The last line in the log then says how far it got. Don't
  read any later case out of it.
- It opens no codec. The sound in the MP3 streams isn't real MP3.

## Checks before any case counts

- The structure is 140 bytes.
- The "in the file" lines have the header that the case's table row
  says, with fccHandler 00000000 and start 0. If one doesn't, that case
  doesn't count.
- Case 2 (the control, dwSampleSize 2) gives dwSampleSize 2, and its
  reads start at byte 2 * sample: place 0, 2, 4 and 6 for samples 0 to
  3. The read of samples 1 to 4 (`samples 4`) gives 8 bytes from place
  2. If it gives anything else, the probe or our understanding of the
  API is wrong, and the other cases aren't used until that is known.

Where a read's bytes are in the sound more than once, `place` has the
first place only, and `(of n)` says n. Only case 5's reads of one
sample have one byte each, so their place isn't evidence. Its read of 4
samples is. For the last two reads, the sample is 2940 divided by the
block align, rounded down, and the one before it:

- The first is the first sample of chunk 2 where the block align divides
  2940 (cases 1, 2, 3 and 5). With 1152 (case 4) that is sample 2.
- The second is a read of 2 samples that starts one sample earlier. It
  goes across the end of the first chunk. In case 4 it starts at
  sample 1.

## The cases and the header they have

| Case | Format | Block align | dwSampleSize | dwLength |
|---|---|---|---|---|
| 1 | 16-bit mono PCM | 2 | 0 | 5880 |
| 2 | the same, the control | 2 | 2 | 5880 |
| 3 | the same | 2 | 4 | 5880 |
| 4 | MP3 header | 1152 | 0 | 4 |
| 5 | MP3 header | 1 | 0 | 4 |

Each has 4 chunks of 2940 bytes. Windows 11 (build 26200, the 64-bit
DLL, probed with other files of ours) gives the block align for each of
these kinds of stream. It isn't what Windows 98 has to do.

## What each result means

For each case, look at AVIStreamInfo's dwSampleSize and at where the
reads start. A read of sample s starts at:

- **A (block align):** byte s * block align.
- **B (chunks):** byte s * 2940, with the whole chunk (2940 bytes,
  1 sample). This is what rust-dos does on main where dwSampleSize is 0.
- **C (header's size):** byte s * dwSampleSize of the header (only case
  3 has one that isn't 0 or the block align).
- **D:** anything else, an error, or no data.

1. **Case 1 (the game's kind of stream).**
   - Size 2 and A: the fix is right for this kind of stream.
   - Size 0 and B: the fix is wrong. Windows 98 reads whole chunks, and
     the cause of the missing sound has to be looked for again.
   - Size 0 and A: reads are by blocks but the info keeps 0. The fix has
     to leave the info's size as it is and change only the reads.
   - Size 2 and B, or D: the fix isn't shown right. Change nothing until
     it is understood.
2. **Case 3.** Size 2 and A: the header's size isn't used, as in the
   fix. Size 4 and C: the header's size is kept when it isn't 0, so the
   fix has to apply only where it is 0. Anything else: D.
3. **Cases 4 and 5 (formats other than PCM).**
   - Size = block align (1152 and 1) and A: the fix is right for them.
   - Size 0 and B: they have one sample a chunk on Windows 98, so the
     fix has to be limited to PCM, or to the rule that the results
     show. Case 4 and case 5 may differ: then the rule depends on the
     block align, and needs another probe to find it.
   - Case 4's reads of samples 2 and 3 also say what becomes of the
     bytes that are left over at a chunk's end (2940 - 2 * 1152 = 636).
     Windows 11 started sample 2 at the second chunk (place 2940). Place
     2304 is the plain A, and rust-dos's fix gives that. A difference
     there is a separate one from the sample size: it gets its own
     issue, and doesn't decide whether the sample size is right.
   - An error when the file is opened: Windows 98 refuses that stream.
     It says nothing about the size.
4. **Reads at the end of the header's length.** Cases 4 and 5 have a
   length of 4, so the read of sample 4 is the first one past it. The
   value it returns is recorded. Windows 11 gave data where there was
   any, and rust-dos gives AVIERR_NODATA (80044073) or, at the length
   itself, 0 samples. It doesn't decide the sample size either.
5. **A read across two chunks.** 2 samples: bytes 4 (cases 1 to 3), 2304
   (case 4) and 2 (case 5), in one read, from the place that A gives.
   Fewer bytes mean that a read stops at a chunk's end on Windows 98.
   That is a separate difference (rust-dos runs on), with an issue of
   its own if it's shown.

Only the results of this run count. If any case is D, or the checks
fail, it is called unverified in #2454, with this list.

The version of AVIFIL32.DLL in the log says which DLL was tested. Its
version has to be one that comes with Windows 98 SE on this image.
Otherwise the result says so.
