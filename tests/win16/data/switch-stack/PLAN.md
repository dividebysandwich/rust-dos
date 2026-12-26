# STKPRB: the cases and the log

This is a short description, written after the run. It has the cases and
the log's format. The comments in `src` refer to this file.

## The cases, in the order they run

The block is 6000h bytes from GlobalAlloc. It isn't the program's
automatic data segment. Each of its words starts with a different value.
(uStackPointer, uStackTop) is A = (2000h, 1000h), B = (2200h, 2200h) or
C = (1E00h, 3000h).

| Cases | BP before the call | Pairs |
|---|---|---|
| C1, T1, T2, T3, C2 | in a plain frame | A, B, C |
| C5, T7, C6 | in a far function's frame: the saved BP made odd, DS saved | A |
| C3, T4, T5, T6, C4 | outside any frame, in words above it | A, B, C |
| C7, T8, C8 | in a plain frame, with writes while switched | A |

The C cases are controls, and all of them use A. They go through the same
steps without the arguments and the two calls. BP - SP is 10h in T1-T3 and
T8, 12h in T7, and 3Ch in T4-T6.

- **Known values:** the 300h bytes below SP on the old stack have a
  pattern. Above SP are eight locals (D0D7h up to D0D0h, from low to
  high). In the far frame, the saved DS comes next. Then come the saved
  BP, the return address, three arguments (A3A3h, A2A2h and A1A1h) and 32
  words (C0DFh down to C0C0h).
- **Between the calls:** the program changes AX, BX, CX, DX, SI, DI and
  the flags. BP stays as it is.
- **T8, C7 and C8** push EEE1h and EEE2h and take them off again. Then
  they write EEE3h to a local (BP - 4) and EEE4h to an argument (BP + 6),
  both through SS.
- A fault would end the run, so the cases most likely to fault are last.
  If SS:SP at the end of a case isn't what it was at the start, no more
  cases run.

## The log

Values are hexadecimal, except for the tick, the status, the counts and
whether the writes were made (1 or 0). The number of words in the
recorded part of the old stack is hexadecimal too. Each case has:

- its name, uStackPointer, uStackTop and the tick
- the status (0: the case ran), the old stack's segment, its words at
  0Ah and 0Eh, and the block's selector
- the case's SP and BP, and the part of the old stack it records
- the registers in all four snapshots
- **for each pair of snapshots** (S0-S1, S1-S2, S2-S3 and S0-S3), a line
  for each register or word that differs, and their number. "old-head" is
  the old segment's first 16 bytes, "old-stack" is the part of it that is
  recorded, and "block" is the block. The four-digit number is the word's
  offset in that segment.
- the nine words from BP - 6 to BP + 10, read through SS before the calls
  and between them
- whether T8, C7 or C8 made their writes
- whether SS:SP at the end is as it was at the start

The probe itself makes the changes from S1 to S2. The C cases show
whether recording changes anything else.
