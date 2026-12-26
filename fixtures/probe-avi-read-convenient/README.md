# AVIStreamRead with AVISTREAMREAD_CONVENIENT on Windows 98 SE

This probe was for #3844. Grom (2002) reads its film after New game with

    AVIStreamRead(stream, 0, AVISTREAMREAD_CONVENIENT, buffer, 0x10047,
                  NULL, NULL)

and the built-in AVIFIL32 refused that with AVIERR_BADPARAM, a rule
taken from Windows 11. `fixtures/probe-avi-read-win98` has no read with
AVISTREAMREAD_CONVENIENT (-1), no buffer, a small buffer or a read at
the end, so the probe asks Windows 98 SE's AVIFIL32 about those.

`avicnv.c` makes six AVI files of one stream each, with its own code,
and opens each with AVIStreamOpenFromFileA. It opens no codec:

1. video, a frame in each chunk, of 100, 300, 200 and 400 bytes
   (`dwSampleSize` 0, `dwLength` 4), the kind Grom reads;
2. video, four chunks of 16 bytes, `dwSampleSize` 4 and `dwLength` 16;
3. 16-bit mono PCM (block align 2), four chunks of 300 bytes,
   `dwSampleSize` 2 and `dwLength` 600;
4. 16-bit stereo PCM (block align 4), eight chunks of 14 bytes, which
   hold 3 blocks and 2 bytes more, `dwSampleSize` 4 and `dwLength` 28;
5. and 6. streams 1 and 4 with a `dwStart` of 3.

For each it logs AVIStreamInfoA's `dwStart`, `dwLength`,
`dwSampleSize` and `dwSuggestedBufferSize`, and then a list of reads:
`reads` and `more` in the source for streams 1 to 4, `starts` for 5
and 6. A read is logged with its start, its count, whether it has a
buffer (of 65607 bytes, as Grom's, or of the size given) and the size
passed, then the result, the values that plBytes and plSamples were
given (NULL where the read had none, 1515870810 = 5A5A5A5Ah where it
left them as they were), how many bytes it wrote into the buffer and
where in the stream's data they start. The data is made so that a few
bytes show where they come from, and holds no EEh byte, which the
buffer is filled with before each read.

`build.sh` builds `AVICNV.EXE` with Open Watcom 2.0 (`WATCOM` has the
compiler's folder), as `fixtures/probe-avi-read-win98` builds its probe.

## The run

Windows 98 SE (Windows 4.10, build 2222; AVIFIL32.DLL 4.3.0.1998) on the
standard machine of [guest-probes.md](../../docs/guest-probes.md) in
86Box 6.0, with nothing changed by `--set`. The log is
`results-win98se-86box.txt`, with CRLF turned into LF:

```
rust-dos-lock shared --name guest-probe-avicnv -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put AVICNV.EXE='C:\AVICNV\AVICNV.EXE' --run 'C:\AVICNV\AVICNV.EXE' \
    --log 'C:\AVICNV\AVICNV.TXT' --done done \
    --out fixtures/probe-avi-read-convenient/results-win98se-86box.txt \
    [--rust-dos RUST-DOS --rust-dos-out results-rust-dos.txt]
```

An earlier run of the program without `more`, `starts` and streams 5
and 6 gave the same lines as this one for the reads they share.

`results-rust-dos.txt` is the same program on rust-dos's built-in
Windows 98 SE, from a build of the pull request's branch, through the
same script with `--no-86box`. Only its second line differs from
Windows 98's: the built-in AVIFIL32.DLL has the version 4.0.0.950.

## Results

**plBytes and plSamples may both be NULL**, with any count,
AVISTREAMREAD_CONVENIENT included, and with a buffer or without one.
The read then does what it does with them. Grom's read gives the first
frame, 100 bytes.

**A video stream has a sample in each chunk.** AVIStreamInfo gives a
`dwSampleSize` of 0 for stream 2 too, whose header has 4. Every read
gives the whole chunk at its start, whatever the count:
AVISTREAMREAD_CONVENIENT, 0, 1, 2, 5, 1000 or -2. With no buffer it
gives the chunk's size and 1 sample. A buffer of 0 bytes gives
AVIERR_ERROR (800440C7h), and one smaller than the chunk
AVIERR_BUFFERTOOSMALL (80044074h), with the chunk's size in plBytes and
0 in plSamples. The data ends at the last chunk: in stream 2, sample 4
has no data, though `dwLength` is 16.

**A stream read by blocks** (3 and 4) reads as `block_read` in
`src/win32/vfw/avifil32.rs` describes: AVISTREAMREAD_CONVENIENT is the
rest of the chunk's whole blocks, a buffer takes whole blocks, one
smaller than a block (or of 0 bytes) gets 0 bytes and 0 samples with
no error, a read runs on across chunks with the bytes left over after
a chunk's blocks, and with no buffer the count asked for isn't cut by
the end of the data. Its data ends where its blocks end: in stream 4,
sample 24 has no data, though `dwLength` is 28. Counts that aren't
AVISTREAMREAD_CONVENIENT:

- 0 is as many blocks as the size holds: 50 for a buffer of 101 bytes
  in stream 3, all that is left in a buffer of 65607, and 0 with no
  buffer and a size of 0;
- -2 is as many as 7FFFFFFFh bytes hold (1073741823 blocks of 2,
  536870911 of 4) with no buffer, and all that is left in a buffer of
  65607 bytes.

**Errors.** A start with no data after it gives AVIERR_FILEREAD
(8004406Dh), or AVIERR_ERROR with a size of 0, whether there is a
buffer or not, in all four streams. A start before `dwStart` gives
AVIERR_BADPARAM (8004406Ah) and leaves plBytes and plSamples as they
were. Every other error sets both to 0, except AVIERR_BUFFERTOOSMALL
in a video stream (above).

## What it doesn't show

- a negative `dwStart`, or a `dwLength` smaller than the data;
- audio streams whose chunks are smaller than a block or empty, and
  streams that are neither audio nor video;
- a buffer that a read can't write to;
- 0 samples with no buffer and a size other than 0.
