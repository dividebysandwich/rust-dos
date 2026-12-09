# Probe: code coverage against the instruction trace

`ticks.asm`, built with `-DDIV=5041 -DBUSY`, sets the PIT to 236.7 Hz
and loops on a `JMP $`, while its IRQ 0 handler counts the ticks: eight
instructions in all. `probe.py` builds it with nasm and runs it in the
rust-dos program it is given with `--deterministic` to 2000 ms. Then it
turns on both the trace and code coverage for one emulated second,
pages the whole trace out as JSON and counts each CS:IP of the
program's segment, and reads `GET /api/coverage?seg=SEG` in one
request:

```
python fixtures/probe-debug-coverage/probe.py RUST_DOS
```

It needs `nasm` on `PATH`. It starts the program with
`--debug-server 127.0.0.1:0` and its own `--log`, in a temporary folder
that it deletes at the end. The sizes are the bytes of the replies; the
probe takes no timings.

`results.txt` is its output with a release build of main (1.10.1,
dc7da15) and of f4f15ca9e. What it shows:

- On main, learning the 8 addresses takes paging 2,999,528 trace
  entries, 1,373,484,410 bytes of JSON (about 1.37 GB), and `features`
  has no `coverage`.
- At f4f15ca9e the same trace is taken, and one coverage request of 621
  bytes gives the same 8 addresses, with the same count for each as the
  trace, and their lengths.
