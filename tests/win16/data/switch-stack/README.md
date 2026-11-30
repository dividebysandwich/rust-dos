# SwitchStackTo and SwitchStackBack on Windows 98

This probe is for #2520. It records what the two KERNEL functions change
that a program can see.

`src/stkrec.asm` makes the calls. In each case it takes four snapshots:
S0 before SwitchStackTo, S1 after it, S2 before SwitchStackBack and S3
after it. Each has 14 registers, the first 16 bytes of the old stack's
segment, part of the old stack, and the whole new block. `src/stkprb.c`
fills the block with a pattern and logs every difference between
snapshots. It looks for no particular change. `PLAN.md` has the cases and
the log's format.

It ran twice in one boot, on one copy of Windows 98 SE in rust-dos. The
copy isn't a fresh install, and its history is unknown. **This isn't a
real PC, and it isn't Windows 3.1.** In both runs, all 16 cases finished
with no log failures. With the ticks and the selectors replaced by
placeholders, their logs are the same. In every control, the calls' two
steps (S0 to S1 and S2 to S3) changed nothing.

`STKPRB.TXT` is the probe's log. It has both runs, each from its
`== start` line to its `== end` line. `results.txt` is a summary of it.
The tests in `tests/win16/win16_switch_stack_tests.rs` use cases T1, T2,
T6 and T7. No test reads the log or the summary.

## What isn't shown

Not tested:

- DS = the new block, or a block laid out like an automatic data segment
- BP at or below SP, or any BP - SP other than 10h, 12h and 3Ch
- nested or unmatched calls, or a block that is too small
- a DLL as the caller
- messages or task switches while the stack is switched
- other flags before the calls: CF, PF and ZF were always 1 before
  SwitchStackTo and 0 before SwitchStackBack

It doesn't record FS, memory outside the snapshots, or what Windows keeps
itself. A word that is changed and changed back doesn't show. DS had the
same value as the old SS in every snapshot, so a word with that value
could be either one.

**It doesn't show how SwitchStackBack finds the old stack.** The results
fit it reading offsets 2 and 4 of the block and taking BP off the old
stack, but the probe didn't change those words between the calls.

**The tests don't check these changes, which the probe measured:** AX, BX,
CX and DX after SwitchStackTo; BX and CX after SwitchStackBack; the flags;
ES; the word at the old SP - 4; and the return addresses and the old SS
(or DS) that are left below SP on the new stack. They also don't check the
arguments and return addresses that are left below SP on the old stack.

## Files

`STKPRB.EXE` isn't here. Its XXH3-128 is
00ec7e51ed221234094e76356a2cd2da. With Open Watcom's folder in `WATCOM`,
`sh build.sh` builds it in `src`:

    wasm -q -fo=stkrec.obj stkrec.asm
    wcl -q -bt=windows -ml -zW -s -k8192 -l=windows -fe=STKPRB.EXE stkprb.c stkrec.obj
    wrc -q -31 -t STKPRB.EXE

Nobody has built it a second time, so it isn't known whether another
build gives the same bytes.

`stkprb.c` and `stkrec.asm` are copies of the files used, unchanged.
`STKPRB.TXT` is an unchanged copy of the log, with CRLF line endings. In
`build.sh`, only a comment was changed, after the run. `PLAN.md` and
`results.txt` were also written after it. The hashes are SHA-256:

- `src/stkprb.c`:
  35cc6c4a09f58cc03a021fa6191d81cbbc82efa50d7da04007f38323069ecd5e
- `src/stkrec.asm`:
  1595f01ed84b7344e1cbb304720d2f2be5cbcda671d64410e21fbef01632a90f
- the `build.sh` that was used:
  2002f67b7137da5e7140b1dfdae45141bfe4ccb424690ef4b2a1b6a048e857e1
- `STKPRB.TXT`:
  145a58825c26b4da620fe9b3ec5247dc828d94a67f6f949ce096b1abaf970f76
