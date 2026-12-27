# INT 25h and 26h from a Win16 program

This probe was for #3910. Air Command 1.2's setup reads the boot sector
of C: with INT 25h from its 16-bit INSTALL task, with the buffer on its
stack, and drops the flags that the call leaves on the stack with ADD
SP,2. The probe makes the same calls and shows what Windows 98 SE does
with them.

`absrw.c` runs as `C:\PRB\ABSRW.EXE`. Its buffer is filled with CCh
before each call. Then it makes these calls, in this order:

- INT 25h on D: in the count form (CX=1, DX=0, DS:BX the buffer) and in
  the packet form (CX=FFFFh, DS:BX a packet with the buffer's far
  pointer), both addressed by selector;
- the same two on C:;
- INT 25h and then INT 26h on Z:, a drive the machine doesn't have.

For each call it logs CF and AX after it, how far SP moved, the word
left on top of the stack, and the start of the buffer. It keeps SP in
memory across the call, as DOS may change every register but the
segment registers. Each line of `C:\PRB\ABSRW.TXT` is written with the
file closed after it.

`build.sh` builds `ABSRW.EXE` with Open Watcom 2.0 (set `WATCOM` to its
folder) and marks it for Windows 3.10. `make_disk.py` makes `d.img`,
the empty 20 MB FAT16 disk that is D:, from the Windows image (it
copies the image's master boot record code).

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image whose C: is FAT32, with `d.img` as the primary
slave. Its log is `results-win98se-86box.txt`.

```
python make_disk.py w98se.img d.img
rust-dos-lock shared --name guest-probe-absrw -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put ABSRW.EXE='C:\PRB\ABSRW.EXE' \
    --run 'C:\PRB\ABSRW.EXE' --log 'C:\PRB\ABSRW.TXT' --done done \
    --settle 90 --timeout 400 \
    --set "Hard disks.hdd_02_fn=$PWD/d.img" \
    --set "Hard disks.hdd_02_ide_channel=0:1" \
    --set "Hard disks.hdd_02_parameters=63, 16, 40, 0, ide" \
    --set "Hard disks.hdd_02_speed=1997_5400rpm"
```

The log has no `done` line: the INT 26h on Z: never returned, and the
lines before it are those the script printed for the incomplete log.

`results-rust-dos-main.txt` and `results-rust-dos-branch.txt` are the
same program on rust-dos's built-in Windows 98 SE, main and #3917's
branch, with C: a host folder and D: `d.img`. Z: is rust-dos's own
drive there.

## What it shows

- Each call returns with SP two bytes lower and the flags the INT
  pushed on top of the stack: the task pops them itself, as from DOS.
  Main moved SP by 0.
- Windows translates the buffer: both forms on D: read the boot sector
  into the program's buffer, addressed by selector, the packet's far
  pointer included. Main left the buffer as it was.
- A read that works clears CF and leaves AX as the program passed it
  (0003h, AL the drive).
- C:, a FAT32 drive, fails both forms with CF set and AX=0001h, and the
  flags left on the stack have CF set too (0247h).
- Z:, a drive that isn't there, fails with CF set and AX=0207h. Windows
  then wrote bytes of its own into the program's buffer; the branch
  leaves the buffer as it was.
