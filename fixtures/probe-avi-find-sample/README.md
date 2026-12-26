# AVIStreamFindSample on Windows 11

`avifind4.py` asks AVIFIL32's AVIStreamFindSample about audio streams in
12 AVI files that it makes from made-up data. It opens no codec and reads
no sound. No test checks the results.

It ran on 64-bit Windows 11 (build 26200). AVIFIL32's file version is
10.0.26100.7309 (its version text says 10.0.26100.8457). All 12 cases ran
and ended normally. Windows 98's AVIStreamFindSample hasn't been run,
and may differ.

To run it, with a new or empty folder for the AVI files:

    python -I -B avifind4.py OUTDIR

`predictions.md` was written before the run. It also has notes to
ourselves on what each result would mean for our code. "main" in it is
the main branch. The code of our FindSample stays as on main. But its
results change for streams read by blocks whose `dwSampleSize` is 0,
because it takes their samples as fixed-size ones.

In `results.txt`, each line of a search has its kind and then
POSITION:RESULT for each position. -1 is no sample.

## Results

- In `whole` and `leftover`, a position is found, as itself, if it's at
  least 0 and below both `dwLength` and the number of starts (each
  chunk's whole blocks). All the other results are -1. All seven kinds
  of search and both `dwSampleSize` values give the same. That rule was
  seen only after the run.
- None of the three rules in `predictions.md` (L, B and M) fits, so the
  result is UNSETTLED.
- Prediction 1 held. Prediction 3 was wrong: FIND_FROM_START gives the
  position, as the others do.
- In `small`, every result is -1.
- In `short last`, `dwLength` is 4, and 0 to 3 are found. That doesn't
  show what happens at the short chunk.

## Files

All files here have LF line endings. The hashes are SHA-256. The script
and the predictions are the ones from before the run, unchanged. The
original output of the run has CRLF line endings. In `results.txt`, only
those were changed, with `tr -d '\r'`.

- `avifind4.py`:
  1cf1dec663695adcbe78f113a955f9991cb51df8d7d03155fb7d3546e70dbcd1
- `predictions.md`:
  eca04296f1a258953e1de078d1e6610f7a78a5f3330109220a6adce0d00a526d
- the original output:
  86ad85d968911c11d82f9f9fd2653c74ce356e3925ac9acc09bc5c925c9afcd9
- `results.txt`:
  b102cb250bab01c30c3bc01a92c186bf1c229784c298b94da1fb5ab4f7bb13c9
