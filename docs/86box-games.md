# Running a game in 86Box

How to set up an 86Box machine that runs a DOS or Windows game, to see
what the game does on a real PC and compare that with rust-dos.
`tools/game_86box.py` writes the machine from a preset, and writes the
DOS start files (CONFIG.SYS and AUTOEXEC.BAT, with EMS, XMS and upper
memory) into the disk image. The presets are the machines that earlier
comparisons with rust-dos used.

A probe of a single DOS or Windows call doesn't need this: run it with
`tools/guest_probe.py` ([guest-probes.md](guest-probes.md)).

## What you need

- 86Box and its ROM set, of the same version, set up as
  [real-behaviour.md](real-behaviour.md) says ("Setting up, once"). Set
  `RUST_DOS_86BOX` to the program's path. The presets have been used
  with 86Box 6.0 (build 9001) and ROM set 6.0.
- A disk image with the system installed (below). The machine uses the
  image itself, so copy it first and give the copy to the machine.
- The game: its folder, its CD image (ISO, or CUE with its BIN), or
  both.

Keep the images, the machine's folder and anything the game writes on
the drive for game data, and commit none of it (AGENTS.md, "Test
resources").

## Pick a preset

`python tools/game_86box.py --list` prints them.

| Preset | Machine | For |
|---|---|---|
| `dos` | AOpen AX6BC (Award BIOS), Pentium II 350, 64 MB, S3 ViRGE, Sound Blaster 16 at 220h, IRQ 5, DMA 1 and 5 | DOS games from about 1993 on, DOS/4GW and other DOS extenders |
| `dos-486` | AMI 486 board with VLB (`ami471`), 486DX2-66, 16 MB, Cirrus Logic GD5428 VLB, Sound Blaster 16 at 220h, IRQ 7, DMA 1 and 5, Gravis UltraSound at 240h, IRQ 5, DMA 3, VLB IDE, serial mouse on COM1 | DOS games that run too fast on a Pentium, or that time loops against the CPU (up to about 1994); games for the Gravis UltraSound |
| `win98` | AX6BC, Pentium II 350, 128 MB, S3 ViRGE, Sound Blaster 16 PnP | Windows 95 and 98 games with DirectDraw, GDI or software 3D; the machine of the guest probes |
| `win98-voodoo3` | as `win98`, with a Voodoo3 3000 PCI as its only card | Windows games with Glide, Direct3D or OpenGL |
| `win98-voodoo2` | as `win98`, with an S3 Trio64 and a Voodoo2 (4 MB frame buffer, 4 MB textures) | Windows games that want a 3dfx add-on card beside a 2D card, as Voodoo and Voodoo2 owners had |

- The two DOS presets have a Sound Blaster 16 without Plug and Play.
  The PnP card holds no port or IRQ until a PnP utility or Windows sets
  it up, so a DOS game finds nothing there.
- `dos` is fast for many early games. A game that runs too fast, or
  stops at a timing check (a "Runtime error 200" from Turbo Pascal's
  CRT unit, for one), takes `dos-486`.
- `--set SECTION.KEY=VALUE` changes one value, such as
  `--set Machine.mem_size=32768` for 32 MB. Say in the results which
  values you changed.

## The disk image

### Windows 98 SE

Make it once as [guest-probes.md](guest-probes.md) says ("The installed
system"). An image made for rust-dos works too: its boot sector gives
128 heads, where the AX6BC's BIOS gives 16 to 255 by the disk's size
(64 for a disk of 1 to 2 GB), and `--fix-heads` sets the BIOS's in the
image. Install the game's drivers in Windows as on a real PC: the
Voodoo cards need 3dfx's drivers, the S3 cards and the Sound Blaster 16
PnP have drivers on the Windows 98 CD.

### DOS from a Windows 98 image (MS-DOS 7.1)

The quickest DOS disk: a copy of the Windows 98 image, set to start at
the DOS prompt. `--dos-config 7.1` does that (it sets `BootGUI=0` and
`Logo=0` in `MSDOS.SYS`) and writes the start files, which use
`HIMEM.SYS` and `EMM386.EXE` from `C:\WINDOWS` and `MSCDEX.EXE` from
`C:\WINDOWS\COMMAND`. A game that needs MS-DOS 6.22 itself, or one
that breaks on DOS 7.1's FAT32 or its larger kernel, takes the next
kind.

### MS-DOS 6.22

1. Make an empty disk and a machine with the DOS 6.22 boot floppy in
   drive A:. 500 MB is plenty, and stays under DOS 6.22's 2 GB limit
   for a drive:

   ```
   python tools/game_86box.py dos D:/work/dos622-setup \
       --disk D:/work/dos622.img --new-disk-mb 500 --floppy DISK1.IMG
   ```

2. Start it (`86Box -P D:/work/dos622-setup`) and run MS-DOS's setup
   from its first disk: it partitions the disk with FDISK, restarts,
   formats C:, and installs into `C:\DOS`. Change floppies through
   86Box's menu when setup asks.
3. Take the floppy out (`fdd_01_fn` in the folder's `86box.cfg`, or
   86Box's menu) and stop 86Box at the DOS prompt.

Then write the start files with `--dos-config 6.22`.

### The CD-ROM and mouse drivers

DOS has no driver for an IDE CD-ROM drive or a mouse of its own, and
the start files load them from fixed names:

- `C:\DRIVERS\CDROM.SYS`: an ATAPI CD-ROM driver for DOS, such as
  `OAKCDROM.SYS`. Windows 98's startup disk has it, and the Windows 98
  SE CD has it in `WIN98\BASE4.CAB`, which 7-Zip opens. An installed
  Windows 98 doesn't have it. The CD is D:.
- `C:\DRIVERS\MOUSE.COM`: a DOS mouse driver, such as Microsoft's
  `MOUSE.COM`. The presets' mice are a PS/2 mouse (`dos`) and a
  Microsoft serial mouse on COM1 (`dos-486`); Microsoft's `MOUSE.COM`
  8.20 found both.

`--copy-in` puts them there:
`--copy-in OAKCDROM.SYS='C:\DRIVERS\CDROM.SYS'`. A GUEST that ends
with a backslash, or that is a folder on the image, takes the file
under its own name. Without the CD driver, DOS says "Bad or missing"
for it at the start, MSCDEX says it found no drive, and the rest still
works.

## The DOS start files

`--dos-config 6.22` or `--dos-config 7.1` writes these into the image,
and keeps the old ones as `CONFIG.OLD` and `AUTOEXEC.OLD`. CONFIG.SYS
starts with a menu, which picks its default after 3 seconds:

| Item | What it loads | Measured on `dos` with MS-DOS 6.22 | For |
|---|---|---|---|
| `EMS` (default) | `HIMEM.SYS`, `EMM386.EXE RAM I=B000-B7FF`, `DOS=HIGH,UMB` | 32 MB of EMS, 569K free below 640K | Most games. Games that ask for EMS (expanded memory) need it |
| `NOEMS` | `HIMEM.SYS`, `EMM386.EXE NOEMS I=B000-B7FF`, `DOS=HIGH,UMB` | no EMS, 597K free | Games that need the most memory below 640K and no EMS |
| `XMS` | `HIMEM.SYS`, `DOS=HIGH` | no EMS, no upper memory, 545K free | Games that won't start under a memory manager: "processor already in protected mode", "virtual 8086 mode", or a hang at the start (Ultima VII, some demos and own DOS extenders) |
| `CLEAN` | nothing (in 7.1, `DOS=NOAUTO`) | 492K free | Games that fail with HIMEM.SYS too, and checks of what DOS alone does |

MS-DOS 7.1's IO.SYS loads `HIMEM.SYS`, `IFSHLP.SYS` and `SETVER.EXE`
and sets `DOS=HIGH` by itself when CONFIG.SYS doesn't, as the Windows
95 Resource Kit says, so the `CLEAN` item of 7.1 has `DOS=NOAUTO`, which
stops that. The table's figures are from MS-DOS 6.22: `CLEAN` with
`DOS=NOAUTO` hasn't been booted in 86Box yet.

The CD-ROM driver loads in each of them. `I=B000-B7FF` gives the
monochrome text memory to DOS as upper memory: a VGA card doesn't use
it, but a game that writes to a second, monochrome screen would draw
into DOS's memory. Take it out of CONFIG.SYS for such a game.

AUTOEXEC.BAT sets the PATH, the sound cards' lines, and loads the mouse
driver and `MSCDEX.EXE`:

```
SET BLASTER=A220 I5 D1 H5 P330 T6      (dos)
SET BLASTER=A220 I7 D1 H5 P330 T6      (dos-486)
SET ULTRASND=240,3,3,5,5               (dos-486)
```

Give a game's setup program the same values: Sound Blaster 16 (or
Sound Blaster Pro or 2.0 for a game that has no SB16 entry), port 220,
the IRQ above, 8-bit DMA 1, 16-bit DMA 5; music through the AdLib/OPL
at 388; General MIDI through the MPU-401 at 330 (the card's own, in
UART mode), which 86Box sends to the MIDI device chosen in its sound
settings, none in the presets. The UltraSound in `dos-486` is at 240,
DMA 3, IRQ 5. Pick the card with `--dos-config`'s preset:
`game_86box.py dos-486 --disk ...` writes `dos-486`'s lines.

`--boot ITEM` makes another item the one that starts by itself, so a
run needs no key: `--boot XMS`. The menu answers keys too: 1 to 4, then
Enter.

## Putting the game in

Two ways, which can be used together:

- Copy its files onto the image before the machine starts:
  `--copy-in D:/games/TheGame='C:\GAME'` copies the folder and every
  folder in it. The guest gets 8.3 names only, so a host file with a
  longer name stops the copy: rename it first, as the game's own
  installer would have named it. Stop 86Box before changing the image.
- Give the CD image with `--cd` (and `--cd2` for a second disc). In
  DOS it is drive D:, in Windows the first CD-ROM drive. Install the
  game from it in the machine, as on a real PC.

A whole setup in one command, for a DOS game from a CD with MS-DOS 7.1:

```
cp D:/images/w98se.img D:/work/thegame/c.img
python tools/game_86box.py dos D:/work/thegame/vm \
    --disk D:/work/thegame/c.img --fix-heads --dos-config 7.1 \
    --copy-in D:/drivers/OAKCDROM.SYS='C:\DRIVERS\CDROM.SYS' \
    --copy-in D:/drivers/MOUSE.COM='C:\DRIVERS\MOUSE.COM' \
    --cd 'D:/games/The Game (1995)/remote/game.cue'
rust-dos-lock shared --name 86box-thegame -- \
    "$RUST_DOS_86BOX" -P D:/work/thegame/vm
```

## Running it

- Start 86Box under the run lock taken shared (AGENTS.md, "The run
  lock"): 86Box doesn't take it itself. Each machine opens a window;
  86Box has no headless mode.
- Stop it by its process ID when you are done. DOS needs nothing
  first. Shut Windows down from its Start menu instead, or it runs
  ScanDisk at its next start.
- `tools/window_shot.py` saves a picture of 86Box's window by its
  process ID, for comparing what the game draws with rust-dos's
  picture. Pictures stay local: they show the game's screen.
- Sound is muted (`sound_muted = 1` in `[General]`). Set it to 0 with
  `--set General.sound_muted=0` to hear the machine.
- The `dos-486` board's AMI BIOS stops at its first start with a CMOS
  checksum error, as the machine has no setup saved yet. Press F1 to go
  on, or Del for its setup and there "Auto Configuration with BIOS
  Defaults", then "Write to CMOS and Exit". 86Box keeps that CMOS in
  the machine's `nvr` folder, so it asks once per folder. The AX6BC
  presets start with a CMOS the script writes, and don't stop.

## When it goes wrong

| What you see | What to do |
|---|---|
| "Missing operating system", "Invalid system disk" or a hang right after the BIOS, with an image made for rust-dos | `--fix-heads` |
| "CMOS checksum error" on `dos-486` | the first start of the folder: see "Running it" |
| The game says it needs expanded memory or EMS | the `EMS` item |
| "Not enough memory", with EMS free | the `NOEMS` item, which leaves 597K free |
| The game stops at a memory manager or V86 mode, or hangs at its start under EMM386 | the `XMS` item |
| No sound, or a hang at the sound test | the setup's values against the `BLASTER` line; a Plug and Play card in DOS (use a DOS preset); the IRQ in the game's own configuration file |
| No D: drive | `C:\DRIVERS\CDROM.SYS` is missing, or `--cd` wasn't given |
| No mouse | `C:\DRIVERS\MOUSE.COM` is missing |
| The game runs too fast | `dos-486` |
| Windows starts ScanDisk each time | 86Box was stopped while Windows ran: shut it down from the Start menu once |
| A 3D game draws nothing or falls back to software | the card's driver isn't installed in Windows, or the game wants the other Voodoo preset |
