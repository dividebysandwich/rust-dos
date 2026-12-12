# Probe: does a BIOS service preserve DF?

`probe-int10-df.asm` is a boot-sector probe (see
`tools/bios_probe/boot.inc`). Each test sets DF with STD,
makes one BIOS call, and stores the flags word it left as
one 2-byte record. Test 0 is INT 10h AH=10h AL=10h (set one
DAC register), the call Quien94 makes in a backwards LODS
loop; the rest are INT 10h functions that share the return
path, plus INT 11h, 12h, 16h AH=01h and 13h AH=00h.

Run:

```
python3 tools/bios_probe.py fixtures/probe-int10-df/probe-int10-df.asm \
    --rust-dos /path/to/rust-dos --record 2 \
    --out fixtures/probe-int10-df/results.txt
```

`results.txt` is that run (86Box 6.0, the five vendor ROMs,
no input), on the fixed rust-dos build: every machine,
rust-dos included, left DF (0400h) set on every test, as
the caller left it, and the same flags word (`0646h`) on
all but the last test. Test 18 (INT 1Ah AH=00h) is the one
the runner marks: the real BIOSes left `0696h` there (SF
set by their tick comparison) where rust-dos left
`0646h`; DF is set in both. Before the fix, rust-dos left
`0246h` on every test: DF cleared, differing from every
real BIOS on all of them.
