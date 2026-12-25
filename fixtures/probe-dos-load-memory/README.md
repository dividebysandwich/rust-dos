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
asks for more memory than there is, BAD.EXE's header is longer than its
file, and DIV.COM writes a line to the log and divides by zero. DIVP.COM
starts DIV.COM as its child, and logs what AH=4Dh gives for it.

## Results

| | cleared | marks | INT 01h, 03h, 04h |
|---|---|---|---|
| MS-DOS 6.22 | nothing | kept | an IRET at 0070:06F4 |
| Windows 98 SE, DOS mode | nothing | kept | an IRET in segment 0070h |
| Windows 98 SE, DOS box | nothing | kept | an IRET in segment 0070h |

That holds for .COM and .EXE programs, for children, for programs that don't
start and after a divide overflow. In DOS mode the prompt after the batch
file was compared as well. What does change, 3 to 69 paragraphs from one run
to the next, is what DOS itself writes as it opens files and starts
programs.

A child that divides by zero ends alone: its parent goes on, and AH=4Dh
gives it 0100h, the termination type of Ctrl+C.

After run 8, which leaves the three vectors on a handler of its own and
ends, all three systems leave them there, in memory that is free again.

## A program's own memory

`O.BAT` runs OWN.COM and OWNX.EXE (`own.inc`) after FILL.COM has filled the
free memory with A5h, from the prompt and as FILL's children. For a child,
FILL marks what DOS could copy from it with 5Ah, and 7Ch to 7Fh of its own
PSP with 3Ch (`fill.asm`). MS-DOS 6.22 and Windows 98 SE in its DOS mode do
the same:

- Behind the program's image all is as FILL left it, for a .COM too. The
  word at SS:SP of a .COM is 0.
- DOS has no use for 3Ch to 3Fh, 42h to 4Fh, 53h to 5Bh and 7Ch to 7Fh of
  a PSP. A child gets them from its parent's PSP. It doesn't get what is
  behind the parent's second FCB.
- A program from the prompt has zeros in the first three, and A5h in 7Ch
  to 7Fh.
- A child gets all 128 bytes that its parent's pointer leads to as its
  command tail, with no CR added. From the prompt, the bytes behind the
  tail hold A5h.
- On MS-DOS, the PSP of a program from the prompt is where FILL's was, and
  FILL wrote 5Ah over 7Ch to FFh as it ended. So the A5h there was written
  after that, by DOS or by COMMAND.COM.

## What rust-dos does

As on the three systems, no paragraph is cleared, both marks stay, and the
three vectors are at an IRET in segment 0070h that the interrupts come back
from (`results-rust-dos.txt`). Fewer paragraphs change, 2 to 6 from one run
to the next, since rust-dos does most of DOS's work outside the machine's
memory. Before the change (`results-rust-dos-main.txt`), an .EXE from the
prompt found 4 to 9 paragraphs of DOS's memory cleared, the three vectors
at a byte 00h and both marks gone, and the prompt cleared 0600h too.

A program's own memory is as on the two systems, too
(`results-own-rust-dos.txt`): the memory behind the image, the PSP's bytes
that a child has from its parent, the word at a .COM's SS:SP and a child's
command tail. From the prompt, 7Ch to 7Fh and what is behind the tail hold
5Ah instead of A5h: the PSP is where FILL's was, and rust-dos, whose shell
has nothing to hand on there, leaves what FILL wrote as it ended.

rust-dos differs from the three systems in this:

- It puts vectors back that point into memory a program has left
  (`bios::restore_ivt` says why), so after run 8 they are at the IRET
  again.
- A divide overflow in a child ends its parent too (#5158).
- BIG.EXE starts (#5141), where the real systems give error 8. BAD.EXE
  gives error 2 (file not found), where they give error 8.
- The PSP has no far call at 05h, which CP/M style programs use, and at
  16h, where the systems have COMMAND.COM's PSP, 0 in a program from the
  prompt (#5147). 2Eh to 31h are 0 until the program's first DOS call. The
  other zeros that only one side has are parts of addresses and of DOS's
  version.
- After a program that DOS didn't end (closed by the player, a frontend or
  the debugger, or ended by a processor fault), and after a system booted
  from a disk, DOS's memory starts over, since such a program may have left
  it in any state. It also does when a program that wants to stay resident
  leaves no memory above it, and isn't kept. That is rust-dos's own choice.

## Files

- `results-msdos622-86box.txt`: MS-DOS 6.22 in 86Box, on the standard
  machine of `docs/guest-probes.md`, as the other two.
- `results-win98se-dos-86box.txt`: Windows 98 SE in 86Box, started to its
  DOS prompt with `BootGUI=0` in MSDOS.SYS.
- `results-win98se-box-86box.txt`: the same system's DOS box (`BOX.BAT`).
- `results-rust-dos-main.txt`: rust-dos at 7f59f07dd, before the change.
- `results-rust-dos.txt`: rust-dos with it.
- `results-own-msdos622-86box.txt`, `results-own-win98se-dos-86box.txt` and
  `results-own-rust-dos.txt`: `O.BAT` on the first two and on rust-dos.
- `fill.asm`: FILL.COM, which fills the free memory, and starts a program
  as its child.

`build.cmd` builds the programs with FASM. The runs, from the repository's
root (`O.BAT` the same way, with FILL.COM, OWN.COM, OWNX.EXE and
`C:\PRB\OWN.TXT`):

```sh
P=fixtures/probe-dos-load-memory
python tools/guest_probe.py --kind dos --image <system>.img \
  --put $P/PRB.COM=C:\\PRB\\PRB.COM --put $P/PRBX.EXE=C:\\PRB\\PRBX.EXE \
  --put $P/BIG.EXE=C:\\PRB\\BIG.EXE --put $P/BAD.EXE=C:\\PRB\\BAD.EXE \
  --put $P/DIV.COM=C:\\PRB\\DIV.COM --put $P/DIVP.COM=C:\\PRB\\DIVP.COM \
  --put $P/P.BAT=C:\\PRB\\P.BAT --run 'CALL C:\PRB\P.BAT' \
  --log C:\\PRB\\PRB.TXT --done done --out results.txt
```
