# Probe: a deterministic run, paced and unpaced

`ticks.asm`, built with `-DDIV=5041 -DBUSY`, sets the PIT to 236.7 Hz
and loops on a `JMP $`, while its IRQ 0 handler counts the ticks into a
dword at CS:0102. `probe.py` builds it with nasm and runs it in the
rust-dos program it is given with `--deterministic`, and `--unpaced` if
asked. It stops at 1000 ms, runs 10 s of emulated time in one resume,
then 10 s more in 1000 resumes of 10 ms, reading the counter after each,
as a script that samples a program's memory does:

```
python fixtures/probe-deterministic-unpaced/probe.py RUST_DOS [--unpaced]
```

It needs `nasm` on `PATH`. It starts the program with
`--debug-server 127.0.0.1:0` and its own `--log`, in a temporary folder
that it deletes at the end, and talks to it over one kept-alive
connection. It prints the host time each part took, so it is a timing
measurement: run it under `rust-dos-lock exclusive`. The instructions
run, the counter and the hash of the 1000 readings don't depend on the
host, and have to be the same paced and unpaced. It exits with 1 if a
resume doesn't stop at the time it asked for.

`results.txt` is its output on Windows with release builds of main
(01b782405) and of 9f226fc1a, paced and with `--unpaced`, each run alone
under the exclusive lock. What it shows:

- Paced, main and 9f226fc1a alike run the 10 s in 9.98 s, at real time,
  and the 1000 resumes take 33.33 s, 33.3 ms a stop: two host frames of
  16.7 ms, though each runs only 10 ms of emulated time.
- With `--unpaced`, the 10 s take 0.02 s and the 1000 resumes 0.36 s.
- All three end at 21000 ms with 62,988,538 instructions run and the
  counter at 4970, and the 1000 readings have the same hash.
