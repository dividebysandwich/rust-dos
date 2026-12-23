# probe-dos-load-memory

What DOS leaves in memory as it starts a program from the prompt and as
the program ends: DOS's own memory from 0500h to the first MCB, the free
memory, and the IRET that INT 01h, 03h and 04h point at. James Bond: The
Stealth Affair runs an INT 3, and hung in rust-dos because the start of an
.EXE cleared that IRET.

`prb.inc` is one program, assembled as PRB.COM and as PRBX.EXE. A resident
copy of it compares DOS's memory with how it was at the end of the run
before, and each run looks at the marks that the one before left at 0600h
and at 8000:0000, runs the three interrupts and leaves new marks. Its
comment gives the letters that `P.BAT` passes. The log counts the
paragraphs that changed, and says where, but not what they hold. BIG.EXE
asks for more memory than there is, and BAD.EXE's header is longer than
its file.

## Results

| | cleared | marks | INT 01h, 03h, 04h |
|---|---|---|---|
| MS-DOS 6.22 | nothing | kept | an IRET at 0070:06F4 |
| Windows 98 SE, DOS mode | nothing | kept | an IRET in segment 0070h |
| Windows 98 SE, DOS box | nothing | kept | an IRET in segment 0070h |

That holds for .COM and .EXE programs, for children, for programs that
don't start, and at the prompt after each. What does change, 3 to 69
paragraphs from one run to the next, is what DOS itself writes as it opens
files and starts programs.

After run 8, which leaves the three vectors on a handler of its own and
ends, all three systems leave them there, in memory that is free again.

## What rust-dos does

As on the three systems, no paragraph is cleared, both marks stay, and the
three vectors are at an IRET in segment 0070h that the interrupts come back
from (`results-rust-dos.txt`). Fewer paragraphs change, 2 to 6 from one run
to the next, since rust-dos does most of DOS's work outside the machine's
memory. Before the change (`results-rust-dos-main.txt`), an .EXE from the
prompt found 4 to 9 paragraphs of DOS's memory cleared, the three vectors
at a byte 00h and both marks gone, and the prompt cleared 0600h too.

rust-dos differs from the three systems in this:

- It puts vectors back that point into memory a program has left
  (`bios::restore_ivt` says why), so after run 8 they are at the IRET
  again.
- BIG.EXE starts (#5141), where the real systems give error 8. BAD.EXE
  gives error 2 (file not found), where they give error 8.
- After a program that didn't end itself (closed by the player, a frontend
  or the debugger, or ended by a crash, a divide overflow included), and
  after a system booted from a disk, DOS's memory starts over, since such a
  program may have left it in any state. That is rust-dos's own choice.

## Files

- `results-msdos622-86box.txt`: MS-DOS 6.22 in 86Box, a 486.
- `results-win98se-dos-86box.txt`: Windows 98 SE in 86Box, started to its
  DOS prompt with `BootGUI=0` in MSDOS.SYS.
- `results-win98se-box-86box.txt`: the same system's DOS box (`BOX.BAT`).
- `results-rust-dos-main.txt`: rust-dos at 7f59f07dd, before the change.
- `results-rust-dos.txt`: rust-dos with it.
- `fill.asm`: FILL.COM, which fills the free memory with 5Ah, so that the
  next program finds no zeros there. The probe doesn't use it.

`build.cmd` builds the programs with FASM. The runs, from the repository's
root:

```sh
P=fixtures/probe-dos-load-memory
python tools/guest_probe.py --kind dos --image <system>.img \
  --put $P/PRB.COM=C:\\PRB\\PRB.COM --put $P/PRBX.EXE=C:\\PRB\\PRBX.EXE \
  --put $P/BIG.EXE=C:\\PRB\\BIG.EXE --put $P/BAD.EXE=C:\\PRB\\BAD.EXE \
  --put $P/P.BAT=C:\\PRB\\P.BAT --run 'CALL C:\PRB\P.BAT' \
  --log C:\\PRB\\PRB.TXT --done done --out results.txt
```
