# avifind4.py: cases, predictions and meanings (written before the run)

AVIStreamFindSample only, on Windows 11. Windows 98's AVIFIL32 is
unverified. Block align 4, with made-up files.

## Cases

- whole: 4 chunks of 12 bytes (12 blocks), `dwSampleSize` 0 and 4, with
  `dwLength` 4 (the chunks), 12 (the blocks) and 20 (past them)
- leftover: 4 chunks of 14 bytes (12 starts, 14 blocks of bytes),
  `dwSampleSize` 0 and 4, with `dwLength` 4 and 14
- short last: 12, 12, 12, 3 (9 blocks), `dwSampleSize` 0, `dwLength` 4
- small: 6 chunks of 3 bytes (no block), `dwSampleSize` 0, `dwLength` 6

Positions from -2 to 3 past the most of `dwLength`, all the bytes / 4
and the chunks. Flags: FIND_POS alone, and FIND_KEY and FIND_ANY each
with FIND_NEXT, FIND_PREV and FIND_FROM_START.

## Predictions

1. Within both `dwLength` and the last start, FIND_KEY and FIND_ANY with
   FIND_NEXT or FIND_PREV give the position itself, whatever
   `dwSampleSize` is.
2. No prediction for positions past `dwLength` but within the last start,
   for those past the last start, or for `small` and `short last`.
3. No prediction for negative positions. FIND_FROM_START gives 0 where
   there is a block.

## What each result would mean (only for streams read by blocks)

For FIND_KEY and FIND_ANY with FIND_NEXT or FIND_PREV, the end is one of:
- **L:** a position is found if it's below `dwLength`. FindSample stays
  as on main.
- **B:** it's found if it's below the number of starts (the whole blocks
  in each chunk). FindSample then uses that number.
- **M:** it's found below either one, whichever is more.

A rule counts only if it fits every position from 0 in all the whole and
leftover cases, for both `dwSampleSize` values and for all four of these
flags. If the result isn't the position or -1 (for example, the last
sample), or it depends on the flag, the stream or `dwSampleSize`, it is
UNSETTLED. Then FindSample stays as on main, and the difference goes in
the issue. `short last` shows only what Windows 11 does: our short last
chunk is a sample of our own. `small` keeps main's code whatever it
shows. FIND_POS alone, FIND_FROM_START and the negative positions change
nothing here. They go in the issue if they differ from our code.

A timeout, a crash or a case that wasn't run leaves the result UNSETTLED.
