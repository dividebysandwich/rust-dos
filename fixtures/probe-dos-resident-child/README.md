# probe-dos-resident-child

What becomes of a program that stays resident when the program that started
it ends, and where DOS puts the next one: #5647. A loader such as
FMPLOAD.COM, started with LOADHIGH, starts a driver that stays, and ends.
rust-dos loaded the next program over the driver.

`rc.asm` is one program under three names: PAR starts KID, KID stays
resident by INT 21h AH=31h or INT 27h, and RC writes the chain of memory
blocks with their owners to the log, before and after. Its comment gives the
letters that `R.BAT` passes, which are the names of the cases in the log.
KIDX.EXE is the same child as an .EXE file, BIGX.EXE one that needs more
memory than upper memory has, and SMALL.EXE one that takes little.

## Results

MS-DOS 6.22 and Windows 98 SE in its DOS mode do the same, in every case
here:

- The child keeps each block it owns, a second one it allocated included,
  after its parent has ended, by INT 21h AH=4Ch, AH=00h, INT 20h or AH=31h.
  The vector it hooked still leads to it, and it is whole.
- One that stays without giving its environment back keeps that as well: PAR
  in `pu3s3`, which stays resident itself.
- The parent's own blocks are free again, also below the child's. The next
  program from the prompt gets the largest free block. That is the one above
  the child, or the parent's, below the child, where the parent had more
  memory than there is above (`pu3s4g`). An .EXE that asks for little goes
  below the child, into the first block that has room, which is also the
  smallest there (`SMALL.EXE after pu3s4h`). Its block is AEh paragraphs:
  its PSP, the three pages of its header less the header, though the file
  ends inside the third, and MAXALLOC.
- LOADHIGH runs its program with upper memory linked and the strategy 0080h
  (upper memory first), also a program that is too big for upper memory and
  runs low. Where a program before had set a fit, it is 0081h, with that
  fit (`LH from 1` to `LH from 8`). Both are back as they were after it,
  also where its program changes them (`LH p13s4`).
- With upper memory linked and strategy 0080h, a child goes to upper memory
  if what it needs fits there, though conventional memory has a larger block
  free, both as a .COM and as an .EXE that asks for all there is. If it
  doesn't fit, it goes low. With 0040h (upper memory only) EXEC then fails
  with error 8. A .COM fits where there is room for it, its PSP and some
  bytes more: 192 aren't enough, and 256 are (`pl3s40` to `pl3s49`).
- With upper memory unlinked and 0080h, both go low (`p83s4`).
- The environment that EXEC makes for a child goes by the strategy too. With
  0080h it is in upper memory also for a program that goes low, as KIDX.EXE's
  in `pl3s4B` and BIGX.EXE's from LOADHIGH. With 0002h (last fit) and
  upper memory linked it is at the end of upper memory (`p23s4`).
- A program that makes a PSP (AH=26h), switches to it (AH=50h) and ends
  with AH=4Ch gives nothing back: DOS frees what the made PSP owns, a block
  it allocated, and the program's own blocks stay in use ("made PSP"). A
  child that does this ends at its parent (`pups4`).
- A program that is started without LOADHIGH and sets the link and the
  strategy leaves both set for the next program from the prompt.

## What rust-dos does

With #5647's fix, rust-dos does all of this but:

- The prompt unlinks upper memory and sets strategy 0 after each program
  (#5654), so LOADHIGH always starts from there too.
- A program from the prompt has no block for its environment (#1441).
- A child with a block at the end of conventional memory doesn't stay
  (`pu3e4`), as a program from the prompt that keeps such a block doesn't
  (#5665).
- A child that ends as a PSP it made ends at the prompt, and its memory is
  freed (#5662).
- An .EXE from the prompt that asks for all there is gets one paragraph
  less (#5669).
- What a program that ends had hooked into its own memory is put back.
  That is rust-dos's own choice, and not from the probe.

Not tried (#5669 has the first four): the fit's part in where the program
itself goes, as the children with a fit took the largest block; a child
whose largest free block is in upper memory with strategy 0 to 2 and the
link on; 0040h with upper memory unlinked; a .COM of more than FE00h bytes,
to which rust-dos gives less room for its stack; strategies 0041h and 0042h
(Windows 98 SE restarted after the first in an earlier run); a made PSP that
ends in another way or comes from AH=55h (#412 is about one that stays), and
a child that stays after it moved itself or gave its PSP's block back.

## Files

- `results-msdos622-86box.txt`: MS-DOS 6.22 in 86Box, on the standard
  machine of `docs/guest-probes.md`, as the next.
- `results-win98se-dos-86box.txt`: Windows 98 SE, started to its DOS prompt
  with `BootGUI=0` in MSDOS.SYS.
- `results-rust-dos-main.txt`: rust-dos before #5647's fix. The child is
  gone, and the next program has its memory, in every case but `pu3s3` and
  `pl3s3`, where the parent stays resident in conventional memory itself.
- `results-rust-dos.txt`: rust-dos with the fix. It differs from both systems
  in the lines that show the link and the strategy after a program that set
  them (#5654), in where the program after it goes, and in the cases listed
  above.

The first two ran with HIMEM.SYS, EMM386.EXE NOEMS, DOS=HIGH,UMB and
FILES=30 in CONFIG.SYS, and no resident programs of the systems' own.
WIN.COM in their lists is the probe `fixtures/probe-dos-int21-interrupts`,
which ran before.

`build.cmd` builds the programs with FASM. The run, from the repository's
root, with that CONFIG.SYS (and on Windows 98 its MSDOS.SYS) given by `--put`
as well:

```sh
P=fixtures/probe-dos-resident-child
python tools/guest_probe.py --kind dos --image <system>.img \
  --put $P/RC.COM=C:\\RC\\RC.COM --put $P/RC.COM=C:\\RC\\PAR.COM \
  --put $P/RC.COM=C:\\RC\\KID.COM --put $P/KIDX.EXE=C:\\RC\\KIDX.EXE \
  --put $P/SMALL.EXE=C:\\RC\\SMALL.EXE \
  --put $P/BIGX.EXE=C:\\RC\\BIGX.EXE --put $P/R.BAT=C:\\RC\\R.BAT \
  --run 'CALL C:\RC\R.BAT' --log C:\\RC.TXT --done done --out results.txt
```
