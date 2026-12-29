# probe-dos-int21-interrupts

Whether a DOS or BIOS call that a program makes with interrupts off lets a
waiting interrupt through before it returns. Crime Patrol's menu depends on
it: it waits for the mouse with interrupts off, calling INT 21h AH=0Bh.

`win.asm` (WIN.COM) turns interrupts off, waits until the timer's request is
up in the interrupt controller, and makes the call. Each line of the log is
the call, the ticks the BIOS counted during it, the interrupt flag after it,
and the InDOS flag (INT 21h AH=34h) and the stack ("P" the program's, "D"
another) that the program's INT 08h handler found. Where no tick was
counted, the handler ran after the call.

"sweep" is a map of the functions, 16 to a line from 00h on, called with
arguments that do no harm, most of them wrong: "1" let the tick in, "."
didn't, and a blank wasn't tried. It doesn't tell InDOS or the flag after
the call, which only the functions with a line of their own have.

## Results

MS-DOS 6.22 and Windows 98 SE in its DOS mode agree on INT 21h:

- The timer's interrupt is taken inside the call, for each function tried
  but 33h, 50h, 51h, 62h, 64h and those DOS doesn't have: 6Dh and up on
  MS-DOS 6.22, 74h and up on Windows 98 SE. (On Windows 98 SE the count of
  ticks moves by 0 or -1 over 2Ch and 2Ah, though the handler ran in them.)
- A call that fails at once does so too: 3Dh with a file that isn't there,
  3Eh with a handle that isn't open, 49h with no block, 48h with too much
  asked. So does 18h, which does nothing. AX=3306h doesn't, as the rest of
  33h.
- The interrupt comes before the function does its work. While AH=25h sets
  INT 08h, the waiting tick goes to the handler from before ("25 hook"),
  and to the program's when that puts the old one back ("25 undo", where N
  marks the program's new handler).
- The handler finds InDOS at 1, and runs on another stack than the
  program's. InDOS is 1 too at the ticks over 40 long reads ("long read":
  the ticks, and the least and the most that InDOS was), though these may
  have come at a call's start.
- It makes no difference that the caller has interrupts on, with the STI
  right before the INT 21h, so that the tick still waits ("sti").
- The call returns with the caller's flag: interrupts are off again, and
  InDOS is 0.
  The lines "child" (InDOS in a child program, by its exit code, and after
  it) say no more than that it isn't left at 1: they don't show whether
  the child ran.
- A call made with interrupts off inside an interrupt's handler lets the
  next one through in the same way ("in handler": two ticks, and the
  second one's handler finds InDOS at 1; on rust-dos before, it came after
  the first handler had ended, with InDOS 0).

INT 16h AH=01h and INT 1Ah AH=00h let the interrupt through too, and
return with interrupts on. INT 10h AH=0Fh and INT 2Fh AX=1600h let it
through and return with them off. INT 16h AH=02h does so only on the machine
that ran Windows 98 SE, which has another BIOS. INT 33h AX=0003h without a
mouse driver does nothing.

## Files

- `results-msdos622-86box.txt`, `results-win98se-dos-86box.txt`: the systems
  in 86Box, on `docs/guest-probes.md`'s machines, Windows 98 SE started to
  its DOS prompt with `BootGUI=0` in MSDOS.SYS. Both had HIMEM.SYS,
  EMM386.EXE NOEMS and DOS=HIGH,UMB in CONFIG.SYS.
- `results-rust-dos-main.txt`: rust-dos before INT 21h did this.
- `results-rust-dos.txt`: rust-dos now. INT 21h's map is MS-DOS
  6.22's, as rust-dos gives itself out as DOS 5.0 there. With
  `dos_version=7.1` the last function is 73h, as on Windows 98 SE. The handler runs on the program's stack there, and the BIOS's calls
  still let nothing through (#5650). There is no long read, as its C: has no
  COMMAND.COM.

Not tried: the functions that are blank in the map, of which most wait for
a key or need a buffer. rust-dos lets interrupts in for them as for the
others. Also not tried, and unchanged in rust-dos: INT 20h, 25h, 26h and 27h, the calls
of a DPMI program that reach DOS through its host, and those of a program
in Windows' DOS box.

Build it with `fasm win.asm WIN.COM`, and run it, from the repository's root:

```sh
python tools/guest_probe.py --kind dos --image <system>.img \
  --put WIN.COM=C:\\WIN.COM --run C:\\WIN.COM --log C:\\WIN.TXT --done done
```
