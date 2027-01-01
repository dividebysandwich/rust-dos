# probe-dos-int0-vector

Where DOS points INT 00h, the divide error. Jungle Jack reads the dword at
0000:0000, that vector, through a null pointer, takes it as a signed time,
and crashes when it is negative (`fixtures/jungle-jack/`).

`vec0.asm` (VEC0.COM) logs the vector, the segment of DOS's List of Lists
(INT 21h AH=52h, DOS's data segment), the first MCB's segment and the sign
of the dword. It also logs what the segments of INT 00h to 3Fh are:

- "D": DOS's data segment;
- "7": 0070h, IO.SYS's;
- "L": other memory below C000h;
- "R": C000h and above, upper memory or ROM;
- "0": a null vector.

`V.BAT` runs it from the prompt (p), after DIV.COM has divided by zero (d;
`fixtures/probe-dos-load-memory` shows that DOS ends such a program), as a
child of a second COMMAND.COM (c), and with a call of the handler by PUSHF
and a far call, as a program that hooked the interrupt goes on to the
handler from before (f). A run that leaves INT 00h on a handler of its own
(h) is followed by one that looks at the vector (k).

`divk.asm` (DIVK.COM, started by `K.BAT`) logs what DOS does as it ends a
child, and a process whose PSP the program made with INT 21h AH=55h.

## Results

| | INT 00h at | DOS's data segment | Dword at 0 |
|---|---|---|---|
| MS-DOS 6.22, DOS=HIGH,UMB | 0116:108A | 0116 | positive |
| MS-DOS 6.22, DOS low | 0019:9257 | 0116 | positive |
| Windows 98 SE's DOS, DOS=HIGH,UMB | 00C9:0F9E | 00C9 | positive |
| Windows 98 SE's DOS, DOS=NOAUTO | 0140:97C8 | 00C9 | positive |
| Windows 98 SE, DOS box | 00C9:0F9E | 00C9 | positive |
| rust-dos before the change | F000:103C | 0160 | negative |
| rust-dos | 0160:1CE0 | 0160 | positive |

All five real systems have the handler in low memory, below the first MCB.
With DOS in the HMA it is in DOS's data segment, and without it in another
segment of DOS's. The vector is the same from the prompt, in a child and
after a divide overflow, and a program that calls the handler itself (f)
is ended: no line says that it came back. rust-dos follows the systems
with DOS=HIGH, also with `dos_high=false`, as its DOS has no other code in
low memory.

After run h all five leave the vector on the handler of the program that
has ended. rust-dos puts such vectors back (`bios::restore_ivt` says why),
so its line k has its own handler again.

The map shows that DOS has most of INT 20h to 3Fh in its own segments too,
where rust-dos has them in the BIOS's (#5797), and INT 0Fh at 0070h
(#1846).

## How DOS ends the program

MS-DOS 6.22 and Windows 98 SE's DOS do the same with a child that divides
by zero, and rust-dos now too:

- The parent goes on after EXEC with CF clear, and AH=4Dh gives it 0100h.
- The child's INT 23h handler isn't called, though the termination type is
  Ctrl+C's, and the parent finds INT 23h as it was.
- The child's memory is free again, and what it wrote to a file that it left
  open is there.
- The message goes to the screen and not to the standard output or the
  standard error, which are in a file (the second with `DIVK 0` only).
- A process with a PSP made with AH=55h goes back to the program that made
  it, when the PSP's terminate address is there. The program is the current
  process again, and AH=4Dh gives 0100h. Other terminate addresses and PSPs
  made with AH=26h weren't tried (#5800).

MS-DOS 6.22 begins a new line for the message: with the cursor at row 10,
column 5 or 0, "Divide overflow" is at row 11, column 0, and the cursor then
at the start of row 12. rust-dos does the same. On Windows 98 SE that text
isn't on the screen (row 19h in the log is below it: not found), so its
message is another one, and the cursor ends at the start of row 13.

AX after EXEC differs between the two systems, so a program can't rely on
it. rust-dos gives 0.

## Files

- `results-msdos622-high-86box.txt` and `results-msdos622-low-86box.txt`:
  MS-DOS 6.22 in 86Box, on the standard machine of `docs/guest-probes.md`,
  as the next three. CONFIG.SYS has HIMEM.SYS, EMM386.EXE NOEMS and
  DOS=HIGH,UMB in the first and only FILES=40 in the second.
- `results-win98se-dos-high-86box.txt` and
  `results-win98se-dos-low-86box.txt`: Windows 98 SE, started to its DOS
  prompt with `BootGUI=0` in MSDOS.SYS, with the same CONFIG.SYS, and with
  DOS=NOAUTO and FILES=40.
- `results-win98se-box-86box.txt`: the DOS box of Windows 98 SE, where
  `V.BAT` runs from a batch file in WIN.INI's `run=` line.
- `results-rust-dos-main.txt`: rust-dos at 5422d0396, before the change.
- `results-rust-dos.txt`: rust-dos with it.
- `results-divk-msdos622-86box.txt`, `results-divk-win98se-dos-86box.txt` and
  `results-divk-rust-dos.txt`: DIVK.COM on the first and third system above
  and on rust-dos.

`build.cmd` builds the programs with FASM. The runs, from the repository's
root:

```sh
P=fixtures/probe-dos-int0-vector
python tools/guest_probe.py --kind dos --image <system>.img \
  --put config.sys=C:\\CONFIG.SYS --put $P/VEC0.COM=C:\\PRB\\VEC0.COM \
  --put $P/DIV.COM=C:\\PRB\\DIV.COM --put $P/V.BAT=C:\\PRB\\V.BAT \
  --run 'CALL C:\PRB\V.BAT' --log C:\\PRB\\VEC0.TXT --done done \
  --out results.txt
```

DIVK.COM runs the same way, with K.BAT and `C:\PRB\DIVK.TXT`.
