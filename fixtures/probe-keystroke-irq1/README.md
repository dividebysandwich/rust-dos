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

`key2.asm` (KEY2.COM) tries more cases. Its first line has the processor's
mode (CR0's PE bit, and the IOPL that PUSHF gives), the INT 16h and INT 21h
vectors, and the keyboard controller's command byte (command 20h) as
`off.asm` (OFF.COM) left it, which runs before and ends with the keyboard
turned off (command ADh). Each other line is the case, the call (the
interrupt's number and AH, 4406 and 0C06 with AL too), `K` or `-`, AX, the
handler's runs, the interrupt flag, whether the timer's handler had acted by
then (`y` or `n`), and how often INT 23h came with the INT 09h handler's runs
at its first.

| Case | How the key comes |
|---|---|
| `off` | as above |
| `ent` | as `off`, with Enter, for the calls that read a line |
| `msk` | IRQ 1 is masked; 6 ticks later the timer's handler takes the mask away |
| `own` | the handler takes the key itself; 6 ticks later the timer's handler sends another, which goes on to the BIOS's |
| `two` | as `off`, for the second of two calls, each made with interrupts off |
| `buf` | the key is in the BIOS's buffer already, and interrupts are off |
| `brk` | as `off`, with C while Ctrl is held |
| `irq` | the key comes while the keyboard's interrupt is off at the controller (bit 0 of the command byte clear), which is then set again; the column after the flag is the handler's runs until then |

## Results

In all runs:

- No call returns a key before the handler ran: the count is 1 in each
  `off` line with a `K`, and the handler always found the buffer empty.
  INT 23h comes after the handler ran for C.
- While IRQ 1 is masked, no call returns the key. INT 16h AH=00h and 10h
  and INT 21h AH=01h, 07h and 08h wait, and return it once the mask is gone.
- A key that the handler keeps is never returned. The calls that wait go on
  waiting, for the next key.
- Inside the handler, before the BIOS's has run, INT 16h AH=01h has no
  key.
- INT 16h AH=01h and 11h return with interrupts on though the caller had
  them off, with a key and without. INT 21h's calls return the caller's
  flag.
- Each call made with interrupts off lets the waiting IRQ 1 in, and the
  next INT 16h AH=01h or 11h has the key, with interrupts off again too.
- INT 21h AX=0C06h lets the key in and then throws it away.
- A key that came while the controller's keyboard interrupt was off gets no
  IRQ 1 when it is turned on again, and INT 16h hasn't the key. This shows
  86Box's keyboard controller, as no BIOS or DOS code takes part.
- The command byte has the keyboard off (bit 4) after OFF.COM: DOS doesn't
  turn it on again. rust-dos does as a program ends, by its own choice.
- Under EMM386 the processor is in virtual-8086 mode, PUSHF gives IOPL 3
  (a monitor with a lower one could make it up), and every other line is
  that of the run without it.

INT 16h leads to the BIOS's own code (F000h) under MS-DOS 6.22, and to
Windows 98's IO.SYS (0070h) under its DOS. They differ in two points:

- INT 16h AH=01h and 11h with interrupts off: the Award BIOS says that
  there is no key in the call that let IRQ 1 in, and the next one returns
  it. The AMI BIOS, and Windows 98's INT 16h, return it in the same call.
- INT 16h AH=00h and 10h return the caller's interrupt flag on both BIOSes,
  and Windows 98's INT 16h turns it on.

rust-dos follows the Award BIOS, that of `docs/guest-probes.md`'s standard
machine, whatever its `dos_version`.

Not tried: a V86 monitor with a lower IOPL and a DPMI client. In a DOS box
of Windows 98 SE, KEY.COM hangs in its first case, as Windows doesn't give
the box the key that command D2h puts in the controller (#5801).

## Files

All in 86Box 6.0. rust-dos has no log here: its built-in DOS makes a
keystroke from the host's key, and none from a byte that command D2h put in
the controller. `tests/dos/keystroke_irq_tests.rs` tries the cases `off`,
`msk`, `own` (for the calls that don't wait) and the plain call on it, with
a key press.

`results-key2-*.txt` are KEY2.COM's, and the others KEY.COM's, from the
same systems:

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

Build them with `fasm key.asm KEY.COM`, and so on, and run them from the
repository's root. For the boot floppy:

```sh
python tools/guest_probe.py --kind dos --image FLOPPY.img \
  --put CONFIG.SYS='A:\CONFIG.SYS' --put KEY.COM='A:\KEY.COM' \
  --run 'A:\KEY.COM' --log 'A:\KEY.TXT' --done done
```

CONFIG.SYS has `DEVICE=A:\HIMEM.SYS /TESTMEM:OFF`, for the EMM386 run
`DEVICE=A:\EMM386.EXE RAM`, `DOS=HIGH,UMB` and `FILES=20`. For KEY2.COM
the command is a batch file that runs OFF.COM and then KEY2.COM, and the log
is KEY2.TXT. Windows 98's runs are the same on C: of its disk image, and
the AMI machine ran the programs from its AUTOEXEC.BAT.
