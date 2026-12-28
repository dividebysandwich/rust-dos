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
`results-rust-dos-branch.txt` and `results-dos-rust-dos-branch.txt`.

## Results

The times are those of 86Box's 8x drive. What counts here is which reads
take none.

| Read | Windows 98 SE | DOS 7.10 | rust-dos at `max` |
|---|---|---|---|
| a file's first 4 KB | 1.2 to 5.2 ms | 3.6 ms | 1 ms |
| the 4 KB after it | 3.5 ms | 3.4 ms | 1 ms |
| the 4 KB after that, and so on | 3.5 ms | 3.4 ms | none for 64 sectors |
| the last read again | 0.02 ms | 3.4 ms, none for one sector | none |
| A again after B | 0.02 ms | 3.6 ms | none |
| A again after 1.1 MB of other reads | 0.02 ms | not run | none |
| three files next to each other, each | 8.6 to 8.8 ms | 8.6 to 8.7 ms | 1 ms |
| 25600 bytes from a start already read | 34 ms | 22 ms | 1 ms |

- **Windows keeps what it read**, at least the last 1.1 MB, and gives it
  again in some 25 us. rust-dos keeps 1.25 MB.
- **DOS reads again**, except for one sector that MSCDEX still has.
  rust-dos takes no time for it at `max`, as Windows does.
- **Reading on takes time on both.** 512 reads of 2 KB took 0.9 s; 113 of
  them took a millisecond or more on Windows and all of them on DOS.
  rust-dos takes 1 ms in 9 of them, so that copying from a CD at `max`
  stays fast. This is the emulator's choice.
- **Another thread runs during a read on Windows.** It counted 43.5
  million in the 911 ms of a 1 MB read, and 49.8 million in 1000 ms while
  the reading thread slept. It does on rust-dos.
- **DOS waits with interrupts on.** Eight reads of 32 KB, 220 ms in all,
  let 4 timer interrupts through whether the caller had interrupts on or
  off, and the caller's flag was as before after each. rust-dos does the
  same. Its eight reads take 3 ms, too short for a tick to show.
