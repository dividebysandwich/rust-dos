# probe-keystroke-irq1

When INT 16h and INT 21h return a key: as soon as the keyboard sent it, or
once its IRQ 1 has come and the program's own INT 09h handler has passed it
to the BIOS's. Rebel Assault II depends on it (#3456).

`key.asm` (KEY.COM) hooks INT 09h with a handler that counts its runs and
notes whether the BIOS's buffer at 40:1Eh was empty. The Space bar's make
code (39h) comes from the keyboard controller, whose command D2h puts a
byte in its output buffer as if the keyboard had sent it, so nobody presses
a key. Then the program makes one call and logs:

- the case and the call (00, 01, 10 and 11 are INT 16h's AH; 06, 07, 08
  and 0B are INT 21h's);
- `K` and AX if it gave a key, `-` if not;
- how often the handler had run as the call returned;
- what the handler found in the BIOS's buffer: `e` empty, `k` a key, `.`
  if it hadn't run;
- the interrupt flag after the call;
- in the `hdl` cases, what INT 16h AH=01h said inside the handler.

| Case | How the key comes |
|---|---|
| `off` | interrupts are off, and the byte waits in the controller when the call is made (`--` makes no call) |
| `msk` | the same, with IRQ 1 masked; `unmasked` is INT 16h AH=01h after the mask is gone and interrupts are on |
| `own` | as `off`, and the handler takes the byte itself and doesn't go on to the BIOS's |
| `dur` | the program already waits in the call, and the timer's handler sends the key |
| `hdl` | as `off`, and the handler reads the byte and asks INT 16h AH=01h before it goes on to the BIOS's |

## Results

In all four runs:

- No call returns a key before the handler ran: the count is 1 in each
  line with a `K`, and the handler always found the buffer empty.
- While IRQ 1 is masked, no call returns the key. It comes once the mask
  is gone.
- A key that the handler keeps is never returned.
- Inside the handler, before the BIOS's has run, INT 16h AH=01h has no
  key.
- INT 16h AH=01h and 11h return with interrupts on though the caller had
  them off. INT 21h's calls return the caller's flag.
- Each call made with interrupts off lets the waiting IRQ 1 in.

They differ in two points:

- INT 16h AH=01h and 11h with interrupts off: the Award BIOS under MS-DOS
  6.22 says that there is no key in the call that let IRQ 1 in, and the
  next one returns it. The AMI BIOS, and the Award BIOS under Windows
  98's DOS, return it in the same call.
- INT 16h AH=00h and 10h return the caller's interrupt flag under MS-DOS
  6.22 on both BIOSes, and turn it on under Windows 98's DOS.

## Files

All in 86Box 6.0. rust-dos has no log here: its built-in DOS makes a
keystroke from the host's key, and none from a byte that command D2h put in
the controller. `tests/dos/keystroke_irq_tests.rs` tries the same cases on
it with a key press.

- `results-msdos622-86box.txt`: MS-DOS 6.22 from a boot floppy on the
  standard DOS machine of `docs/guest-probes.md` (AOpen AX6BC, Award
  BIOS, Pentium II 350), with HIMEM.SYS.
- `results-msdos622-emm386-86box.txt`: the same floppy and machine, with
  `EMM386.EXE RAM` after HIMEM.SYS (`MEM /C` listed it and its expanded
  memory), so that the probe ran in virtual-8086 mode. Its lines are those
  of the run without it.
- `results-win98se-dos-86box.txt`: Windows 98 SE started to its DOS prompt
  (`BootGUI=0`) on the same machine, with HIMEM.SYS.
- `results-msdos622-ami-86box.txt`: MS-DOS 6.22 on a 486DX2-66 with a
  Lucky Star LS-486E board (AMI BIOS of October 1994), HIMEM.SYS and
  SMARTDRV's double buffering driver.

Build it with `fasm key.asm KEY.COM`, and run it from the repository's
root:

```sh
python tools/guest_probe.py --kind dos --image <system>.img \
  --put KEY.COM='C:\KEY.COM' --run 'C:\KEY.COM' --log 'C:\KEY.TXT' --done done
```
