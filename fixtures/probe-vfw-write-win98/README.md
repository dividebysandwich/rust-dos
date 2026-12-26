# Writing AVI files and ICSeqCompressFrame on Windows 98 SE

This probe was for #2925. It asks Windows 98 SE what AVIFIL32's writing
calls and MSVFW32's sequence compression give: the calls a program
makes to record its own films.

`vfwprb.c` runs four cases and logs each call's result:

- **A:** a new file of uncompressed frames, 32 by 16 pixels of 24
  bits, with AVIFileOpenA (OF_CREATE), AVIFileCreateStreamA,
  AVIStreamSetFormat and AVIStreamWrite, and the error cases around
  them. It then reads the file back and logs its chunks.
- **B:** Microsoft Video 1 opened with ICOpen to compress, and three
  frames through ICSeqCompressFrameStart, ICSeqCompressFrame,
  ICSeqCompressFrameEnd and ICCompressorFree, written to a new file
  that it reads back. It runs three times: 16-bit input, 24-bit input,
  and the handler in lower case.
- **C:** ICSeqCompressFrameStart with no codec in the COMPVARS, as
  ICCompressorChoose leaves it for uncompressed frames.

It ran once, in one boot, in 86Box 6.0 (an ax6bc board, a Pentium II at
350 MHz), on a copy of a Windows 98 SE install (4.10.2222) with DirectX
9.0c. The image isn't a fresh install, and the log doesn't name the
DLLs' versions.

`VFWPRB.EXE` was built with Open Watcom. With the compiler's folder in
`WATCOM`, `build.sh` builds it in the current folder.

## Results

The log is `VFWPRB.TXT`.

- **Opening:** OF_WRITE alone on a file that isn't there gives
  AVIERR_FILEOPEN. OF_CREATE | OF_WRITE gives a file whose
  AVIFileInfoA has caps 3 (read and write), no flags, a scale of the
  frame period in microseconds, a rate of 1000000, and the type "AVI
  Default File Handler".
- **AVIFileCreateStreamA:** takes a scale of 0, and a new stream after
  frames of another were written. A released stream stays in the file.
  The stream's AVIStreamInfoA has the info given, caps 0, length 0, and
  later the frames written and the largest as its buffer size.
- **AVIStreamSetFormat:** the first format is taken whatever its size
  (39 bytes in case A). Any other after it gives AVIERR_UNSUPPORTED,
  before frames are written and after. The probe never gave the same
  bytes twice: its "same" calls gave 40 bytes after the first 39.
- **AVIStreamWrite:** before a format, E_UNEXPECTED (8000FFFFh). Each
  call takes one frame and gives 1 sample and its size. -1 writes at the
  end. Past the end, empty chunks fill the frames skipped. Before the
  end, AVIERR_UNSUPPORTED, and the counts aren't written.
- **The file:** headers, then a JUNK chunk that puts the movi list's
  first chunk at 800h, the chunks in the order they were written, and
  `idx1`. After the RIFF, zeros make the file a multiple of 512 bytes.
  A chunk with data is `nndb` in the movi list, an empty one `nndc`. The
  index gives `nndb` to key frames and `nndc` to the others, empty or
  not. The main header has flags 810h, no padding granularity and, in
  case B, a period of 66667 and 3 frames. In case A, with a stream of
  scale 0, it had a period of 1000.
- **ICOpen and ICGetInfo:** Microsoft Video 1 opens to compress, in
  either case of the handler. Its ICINFO has the handler `MSVC`, flags 5
  (VIDCF_QUALITY | VIDCF_TEMPORAL), version 10000h and ICM version 104h.
  It takes 16-bit and 24-bit input, and its output format is 16 bits,
  `CRAM`, with a biSizeImage of 282h for 32 by 16.
- **Sequence compression:** ICSeqCompressFrameStart gives TRUE, sets the
  input and output formats and both frame buffers, lQ 7500 for the
  default, and the key frame count to lKey. lpState stays NULL. Each
  ICSeqCompressFrame returns the COMPVARS's lpBitsOut, with *pfKey 16
  (AVIIF_KEYFRAME) and a size of 578 bytes; all three frames were key
  frames. ICSeqCompressFrameEnd frees the frame buffers.
  ICCompressorFree clears hic, lpbiOut and the flags, and leaves lpbiIn.
- **No codec:** ICSeqCompressFrameStart gives FALSE and changes
  nothing, ICSeqCompressFrame gives NULL and writes neither count, and
  nothing faults.

rust-dos's AVIFIL32 and MSVFW32 follow these, apart from what a test in
`tests/win32/win32_tests.rs` or `src/win32/vfw/writer.rs` says it
doesn't: the period of a scale-0 stream is a guess that fits case A,
case A's MaxBytesPerSec (4608) isn't made, and Microsoft Video 1's
frames are rust-dos's own coding, not msvidc32.dll's bytes.

## Files

`vfwprb.c` and `build.sh` are the files used, unchanged. The log was
written with CRLF line endings. `VFWPRB.TXT` has LF, and leaves out
these lines of the original:

- the bytes of the compressed frames (`data+` and `00db+` lines),
  which msvidc32.dll made;
- all but the first line of each `01db` chunk's bytes, which are the
  probe's own pixels;
- the `????` lines, which the probe's walk printed for the zeros after
  the RIFF.

The hashes are SHA-256:

- `vfwprb.c`:
  12a7d5af0f2d2fc0100efaaa29d7fab7746537ead21cdbb3a7ccaa60d34d383c
- `build.sh`:
  4b0193aa2a387be4bc8ff2b9ccb35069b174d52415c21f9dbabd649a8592681c
- the original log:
  47e2271b505695a02fd4fa80109d496df1625c4542b44b6c832a0eb8a8063a30
- `VFWPRB.TXT`:
  89764f4634a01fa9e4a9b0d1e457550452c3f40c78ca95c3c7f8ab3c3a0986ac
