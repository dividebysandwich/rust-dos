# How long reads from a CD take on Windows 98 SE and DOS

This probe is for #1389: programs that time a read from a CD and divide
by the milliseconds it took stop with a divide error where it takes none.
It asks which reads take time on the real systems, which take none, and
what runs during one.

`make_disc.py` writes the disc, an ISO 9660 image of 170 MB whose files
lie one after the other, with padding between those that should be far
apart. `cdread.c` is a Win32 program that times ReadFile with
QueryPerformanceCounter and timeGetTime. `cdreadd.c` is a DOS program
that times INT 21h AH=3Fh with the processor's time stamp counter, and
counts the timer's interrupts (INT 1Ch) during reads it makes with
interrupts on and off. `build.cmd` builds both.

## The runs

Both ran in 86Box 6.0 on the standard machine of `tools/guest_probe.py`
(`--cd DISC.ISO`), whose drive is an 8x ATAPI one:

- Windows 98 SE, an installed system: `results-win98se-86box.txt`.
- DOS 7.10 with MSCDEX 2.25 and OAKCDROM.SYS, from the boot floppy image
  on the Windows 98 SE CD, without a disk cache:
  `results-dos710-86box.txt`.

rust-dos ran them at the default `cd_speed=max` with 60000 cycles:
`results-rust-dos-branch.txt` and `results-dos-rust-dos-branch.txt`, and
the DOS one with `cd_speed=8x` too: `results-dos-rust-dos-branch-8x.txt`.

## Results

The times are those of 86Box's 8x drive. What counts here is which reads
take none.

| Read | Windows 98 SE | DOS 7.10 | rust-dos at `max` |
|---|---|---|---|
| a file's first 4 KB, near | 1.2 ms | 3.6 ms | 1 ms |
| the same, elsewhere on the disc | 3.7 to 19 ms | 3.6 ms | 1 ms |
| the 4 KB after it | 3.5 ms | 3.4 ms | 1 ms |
| the 4 KB after that, and so on | 3.5 ms | 3.4 ms | none for 64 sectors |
| the last read again | 0.02 ms | 3.4 ms, 0.1 for one sector | none on Windows; on DOS, once the drive read on, 1 ms |
| A again after B | 0.02 ms | 3.6 ms | none on Windows, 1 ms on DOS |
| A again after 1 MB of C | 0.02 ms | not run | none on Windows |
| three files next to each other, each | 8.6 to 8.8 ms | 8.6 to 8.7 ms | 1 ms |
| 25600 bytes from a start already read | 34 ms | 22 ms | 1 ms |

- **Windows keeps what single reads gave**, at a file's start or
  elsewhere, and gives it again in some 25 us, also after 1 MB of another
  file. Of that 1 MB, read in a row in 2 KB pieces, it read most again:
  0.72 s after 0.89 s the first time. rust-dos keeps the last 1.25 MB of
  both, which is its own choice.
- **DOS reads again**, except for one sector that MSCDEX still has. On
  rust-dos only the drive's last read is free for a DOS program.
- **Reading on takes time on both.** 512 reads of 2 KB took 0.9 s; 113 of
  them took a millisecond or more on Windows and all of them on DOS.
  rust-dos takes 1 ms in 9 of them, so that copying from a CD at `max`
  stays fast. This is the emulator's choice.
- **Another thread runs during a read on Windows.** It counted 44.0
  million in the 926 ms of a 1 MB read, and 49.8 million in 1000 ms while
  the reading thread slept. It does on rust-dos.
- **DOS waits with interrupts on.** Eight reads of 32 KB, 220 ms in all,
  let 4 timer interrupts through whether the caller had interrupts on or
  off, and the caller's flag was as before after each. rust-dos does the
  same: with `cd_speed=8x`, 4 in the 239 ms of the reads called with them
  off. At `max` the eight take 3 ms, too short for a tick to show.

MSCDEX's own sector reads (INT 2Fh AX=1508h) weren't timed. On rust-dos
they take the drive's time like DOS's.
