# MAPPRB2: expected results (written before the program and the boot)

The first probe's steps are named 12 and 11 here. A step here changes one
thing of 12's call (a new pin Out, all flags FALSE, ConnectsToFilter
zeros, ConnectsToPin NULL), unless it says otherwise. Out is taken out
before each step that isn't about a pin that is there. None of this is
measured.

- A, 12's call first, as a control: S_OK, with the four values 0 and an
  empty Types key, as before. It is repeated after the steps (Q), with
  the same result.
- B to I, one flag alone, as 1 and then as 2 (bRendered, bOutput, bZero,
  bMany): 1 gives S_OK and writes 1 in IsRendered, Direction, AllowedZero
  and AllowedMany. For 2, no guess: E_INVALIDARG, or S_OK with 2 or 1.
- J, all four as 1: S_OK, unless the mapper refuses some combinations.
- K, a pin to connect to alone: no guess. L, an empty pin name to connect
  to: as with NULL.
- M, a filter and a pin to connect to, neither there: S_OK, and values
  named ConnectsToFilter and ConnectsToPin. N, the same with a filter and
  a pin that are there (this probe's own In): the same, or an error only
  in M.
- O, 11's call again: E_INVALIDARG, with nothing written.
- P, a filter to connect to and an empty pin name: no guess.
- R, a pin that is there, with a type, registered again with the same
  flags, then (S) with bOutput TRUE: S_OK. No guess whether its types
  stay. S changes Direction to 1 if C does.
- T, RegisterFilter of a filter that has pins: S_OK, with the new name
  and merit. No guess whether the pins stay.
- U, a pin with an empty name: no guess. An error, or values and Types
  written in the Pins key itself.
- V, a filter to connect to and NULL for the pin (the last call that can
  go wrong): no guess. A crash ends the log there.
- W, UnregisterFilter: as before, only the class and InprocServer32 stay.

IR41_32.AX's own calls aren't here: its trace ends before it has the
mapper, so it doesn't show them.
