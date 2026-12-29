# probe-dos-resident-child

What becomes of a program that stays resident when the program that started
it ends, and where DOS puts the next one: #5647. A loader such as
FMPLOAD.COM, started with LOADHIGH, starts a driver that stays, and ends.
rust-dos loaded the next program over the driver.

`rc.asm` is one program under three names: PAR starts KID, KID stays
resident by INT 21h AH=31h or INT 27h, and RC writes the chain of memory
blocks with their owners to the log, before and after. Its comment gives the
letters that `R.BAT` passes, which are the names of the cases in the log.
KIDX.EXE is the same child as an .EXE file, and BIGX.EXE one that needs
more memory than upper memory has.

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
  memory than there is above (`pu3s4g`).
- LOADHIGH runs its program with upper memory linked and the strategy 0080h
  (upper memory first), also a program that is too big for upper memory and
  runs low. Both are back as they were after it.
- With upper memory linked and strategy 0080h, a child goes to upper memory
  if what it needs fits there, though conventional memory has a larger block
  free, both as a .COM and as an .EXE that asks for all there is. If it
  doesn't fit, it goes low. With 0040h (upper memory only) EXEC then fails
  with error 8.
- The environment that EXEC makes for a child goes by the strategy too. With
  0080h it is in upper memory also for a program that goes low, as KIDX.EXE's
  in `pl3s4B` and BIGX.EXE's from LOADHIGH.
- A program that makes a PSP (AH=26h), switches to it (AH=50h) and ends
  with AH=4Ch gives nothing back: DOS frees what the made PSP owns, and the
  program's blocks stay in use ("made PSP").
- A program that is started without LOADHIGH and sets the link and the
  strategy leaves both set for the next program from the prompt.

## What rust-dos does

With #5647's fix, rust-dos does all but the last of these, with one limit: a
child with a block at the end of conventional memory doesn't stay, as a
program from the prompt that keeps such a block doesn't.

The last one stays different: rust-dos's prompt unlinks upper memory and
sets strategy 0 after each program (#5654).

## Files

- `results-msdos622-86box.txt`: MS-DOS 6.22 in 86Box, on the standard
  machine of `docs/guest-probes.md`, as the next.
- `results-win98se-dos-86box.txt`: Windows 98 SE, started to its DOS prompt
  with `BootGUI=0` in MSDOS.SYS.
- `results-rust-dos-main.txt`: rust-dos before #5647's fix. The child is
  gone, and the next program has its memory, in every case but `pu3s3` and
  `pl3s3`, where the parent stays resident in conventional memory itself.
- `results-rust-dos.txt`: rust-dos with the fix. It differs from both systems
  only in the lines that show the link and the strategy after a program that
  set them (#5654), and in where the program after it goes.

The first two ran with HIMEM.SYS, EMM386.EXE NOEMS, DOS=HIGH,UMB and
FILES=30 in CONFIG.SYS, and no resident programs of the systems' own.

`build.cmd` builds the programs with FASM. The run, from the repository's
root, with that CONFIG.SYS (and on Windows 98 its MSDOS.SYS) given by `--put`
as well:

```sh
P=fixtures/probe-dos-resident-child
python tools/guest_probe.py --kind dos --image <system>.img \
  --put $P/RC.COM=C:\\RC\\RC.COM --put $P/RC.COM=C:\\RC\\PAR.COM \
  --put $P/RC.COM=C:\\RC\\KID.COM --put $P/KIDX.EXE=C:\\RC\\KIDX.EXE \
  --put $P/BIGX.EXE=C:\\RC\\BIGX.EXE --put $P/R.BAT=C:\\RC\\R.BAT \
  --run 'CALL C:\RC\R.BAT' --log C:\\RC.TXT --done done --out results.txt
```
