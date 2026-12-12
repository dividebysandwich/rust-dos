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

`results-msdos5.txt` is MS-DOS 5.0 (its own IO.SYS and
MSDOS.SYS), booted from a hard-disk image. DF (0400h) is
set in every flags word (`76xx`): DOS preserves it across
all of them. `results-rust-dos.txt` is the same program on
rust-dos's built-in DOS after the fix: `36xx`, DF set on
every test, as MS-DOS left it. Before the fix it was
`32xx`: DF cleared on every test.

The DOS run here used QEMU with SeaBIOS rather than
86Box's Award BIOS: 86Box would not boot this
VHD-derived image (its geometry), under either the raw or
the VHD form, while the BIOS probe in
`fixtures/probe-int10-df/` ran in 86Box as usual. The code
answering INT 21h in `results-msdos5.txt` is MS-DOS 5.0's
own kernel either way; the BIOS under it only loads it.
