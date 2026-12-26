# Audio reads by Windows 11's AVIFIL32

Two probes of how AVIFIL32 reads AVI audio, run on 64-bit Windows 11
(build 26200), with a 64-bit AVIFIL32. They haven't been run on Windows
98, and its AVIFIL32 may differ. Another probe, with fewer cases, has
been run there, and its README says what it covers
(`fixtures/probe-avi-read-win98/`). Each probe here makes its own AVI
files from made-up data, and opens no codec. Some of the
`avi_stream_read_*` tests and
`avi_stream_info_gives_the_sample_size_of_the_reads` in
`tests/win32/win32_tests.rs`, and some unit tests in `src/win32/vfw`,
use values from these results. Values that aren't Windows 11's are our
own rules or main's behaviour. No test reads these files.

All hashes are SHA-256. Those of the files here are for LF line endings,
which the files have in the repository. They don't match a checkout where
Git changes the files to CRLF.

## Sample sizes: `win11-avi-size.py`

`win11-avi-size.txt` has its results for eight streams. The sample size
is the block align in all of them. The output doesn't give the DLL's
file version.

Each stream has 8 chunks of 2940 bytes. The formats, scales and lengths
vary, unlike what the script's first lines say. "data at byte N" is the
first place where the bytes read are in the sound. A short read's bytes
can be in other places too, so N alone doesn't show where it started.

The copy of the script here isn't the one that ran:

- The one that ran: usage line `python -I aviprobe.py OUTDIR [GAME.AVI]`
  (it doesn't use a second argument), no note below that line:
  915ff1a42ce166bd5c9a20d1865e47dca08d194d980c8617f875a38f370ff1c0
- This copy has its own name and no second argument in the usage line,
  and the note. The code is the same:
  57d3e3a11f384ca26c20fd4b953f0f4ce4047026d629fd5c53405a030e486b8e

The results come from the script that ran. Their original output has
CRLF line endings. Only those were changed, with `tr -d '\r'`:

- The original:
  905d03960451dee007cc1c0df11e862327a784731fe454ce5890bd2ef939dd3e
- `win11-avi-size.txt`:
  967c6c450e84d0e83362ef4ef2162c0dd888b73e2e28745f6621c431c5eb3ae3

## Reads: `win11-avi-reads.py`

AVIFIL32's file version is 10.0.26100.7309 (its version text says
10.0.26100.8457). All 104 cases ran and ended normally. The cases, the
predictions and what each result would mean were written before the run,
in `win11-avi-reads.md`. It is unchanged, and calls the script
`aviprobe3.py`:
bee99dea5df4f9f3d29b588712408ae4fc06222cf6987e8c07b03be30645a074

That file also has notes to ourselves, and an older design with a
function `read_length`. The final code differs and doesn't have that
function. In "Tell main" and "main's decision", "main" is whoever
decided. Elsewhere in it, "main" is the main branch.

Here too, the copy of the script isn't the one that ran:

- The one that ran: `aviprobe3.py` in the usage line, no note below it:
  354a1c32d7a48bad36529567b129b58ec203a37a5361aa0d01f02b11860d24af
- This copy has its own name in the usage line, and the note. The code
  is the same:
  5cf6a66c6fc47ce6da217ced0ccfdb0d3b16336200efded9ad4c5e699c9f94c2

`win11-avi-reads.txt` is a short table, made from the raw output (21,427
lines) by `win11-avi-reads-short.py`. The raw output isn't in the
repository, but it's kept. Its SHA-256 is in the table. The table has
each case's chunks, `dwSampleSize` and `dwLength`, the values of
AVIStreamInfo that the probe printed, AVIStreamLength and
TimeToSample(1000), and the result of every read. It leaves out:

- the process ID
- W, U and S, the starts of the three rules that the probe compares
- what the script checks: that each stream opened, AVIStreamInfo worked
  and each case ended normally

It can't make the raw output again. The script relies on the format of
the raw lines, and stops if cases with the same chunks have different
results for the same read. With the raw output it doesn't stop. So
`dwSampleSize` and `dwLength` changed no read at the starts that cases
with the same chunks share. This check depends on running Python without
`-O`, which skips the script's `assert` lines and leaves the tables
empty.

What the table shows about the predictions:

- 1 to 3 and 7 held where they say something.
- 5 held where there are starts past `dwLength`. In `control`, a
  `dwLength` of 8 (the number of chunks) is also the number of starts,
  so reads at and past it give an error. Only the `dwLength` of 2 tests
  the prediction there.
- In 6, CONVENIENT from start 0 held. 0 samples didn't: in the 64 KiB
  buffer, it gives the same as 1000 samples, while CONVENIENT stops at
  the end of the chunk. They differ where that gives more bytes. No
  smaller buffer was tried here. The other probe's results don't show
  if the chunk or the buffer ends that read: its buffer has the size of
  a chunk.
- In `small`, no start has data. In `mixed`, the starts are those of W,
  but the first sample after a chunk smaller than a block gives no bytes
  and no error. In `short last`, the starts are those of W, and the last
  chunk is never read.

The rule for streams read by blocks in `src/win32/vfw` was made from
these results, and describes them. Its exceptions are in the comments
there: 0 samples, the error codes, chunks smaller than a block, and a
short last chunk. The probe didn't try a `dwStart` other than 0, files
without an index, empty chunks, or a buffer with a size of 0 bytes.
