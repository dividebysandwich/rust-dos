# Probe: does MS-DOS preserve DF across INT 21h?

`prb.asm` is a DOS .COM program (build:
`nasm -f bin prb.asm -o prb.com`). Each test sets DF with
STD, makes one call, and logs the flags word it left as
`id XXXX` to PRB.TXT:

- A: INT 21h AH=30h (get version)
- B: INT 21h AH=35h (get vector)
- C: INT 21h AH=25h (set vector)
- D: INT 21h AH=09h (print string)
- E: INT 21h AH=40h (write to stdout)
- F: INT 21h AH=3Ch (create file; closed at G)
- G: INT 21h AH=3Eh (close file)
- H: INT 21h AH=2Ah (get date)
- I: INT 10h AH=0Fh, J: INT 16h AH=01h, K: INT 11h
- L: INT 25h, read sector 0 (AL=2; the stacked flags word,
  taken with `pop ax`, is what INT 25h leaves for its caller)
- M: INT 21h AH=47h (get current directory)
- N: INT 21h AH=3Bh (change directory to DOS), O: back to root

`results-msdos5-86box.txt` is MS-DOS 5.0 (its own IO.SYS,
MSDOS.SYS and COMMAND.COM from a hard-disk image, put on a
bootable floppy) run in 86Box by `tools/guest_probe.py`.
DF (0400h) is set in every flags word (`06xx`): DOS
preserves it across all of them, INT 25h's stacked word
included. `results-rust-dos.txt` is the same program on
rust-dos's built-in DOS after the fix: `36xx`, DF set on
every test, as MS-DOS left it. Before the fix it was
`32xx`: DF cleared on every test. The files differ in the
IOPL bits (`06xx` against `36xx`), a pushf difference
between the host CPUs; only the DF bit is being compared.
Both files are the guest's verbatim output (CRLF); the
guest_probe runs need `--raw` to keep it so.

Build and run (paths are examples):

```
nasm -f bin fixtures/probe-dos-df/prb.asm -o prb.com
python3 tools/guest_probe.py --kind dos \
    --image msdos5-floppy.img --put prb.com='A:\PRB.COM' \
    --run 'A:\PRB.COM' --log 'A:\PRB.TXT' --done done \
    --raw --rust-dos /path/to/rust-dos \
    --out results-msdos5-86box.txt \
    --rust-dos-out results-rust-dos.txt
```

The version is MS-DOS 5.0, the DOS this machine had
installed, not 6.22: the INT 21h/25h return path exercised
here (the kernel's IRET with the result flags in the
stacked word) is the mechanism under test, and the BIOS
half of the evidence is on five vendors' ROMs in
`fixtures/probe-int10-df/`. Tests I, J and K in this probe
(INT 10h, 16h, 11h) are answered by the BIOS, not DOS;
the BIOS probe covers them on the real ROMs.
