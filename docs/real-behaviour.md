# Real-system behaviour

How to show what the real system does, for a change to what the
emulated BIOS, DOS, Windows or hardware does for a program: a call's
result, the registers, memory and flags it leaves, and its side effects
on the machine. AGENTS.md ("Behaviour: closer to the real machine beats
unchanged results") has the short rules. Read this before you write or
review such a change.

Everything here runs on the agent's own machine, with no person and no
real hardware: the real BIOSes and systems run in 86Box, and where a
probe can't run there, real Windows runs in rust-dos (source 3 below).

#3517 is the example used below. 1st Person Pinball drew a box black
because rust-dos's INT 10h character output didn't leave the VGA
sequencer's Map Mask at 0Fh. The first version cited only DOSBox's
source for what the real BIOS does, and changed only the Map Mask after
character output. The probe in `fixtures/probe-vga-int10-registers/`
then showed, on five vendors' BIOSes, that the scroll leaves the Map
Mask at 0Fh too, that both reset one more graphics controller register
each, that they leave the Bit Mask alone, and that rust-dos drew a
character for a hidden page on the page on the screen.

## Sources of evidence

These count as evidence of what the real system does, best first:

1. A probe on the real system: a real PC, with real DOS or Windows
   installed on it.
2. A probe on an emulated real PC that runs the real BIOS ROM and the
   real DOS or Windows, in 86Box. The code that answers the call is then
   the real system's. This is the one to use: the sections below say
   how.
3. A probe on real Windows booted from its own disk image in rust-dos,
   for what the system's own code decides: a call's result, what it
   writes, the errors it gives. The answer then comes from the real
   system's DLLs, and the built-in Windows code a change touches
   doesn't run. Use it only where the probe can't run in 86Box, such as
   an image on which Windows, in 86Box, waits at its new-hardware
   dialogs before the probe starts. rust-dos still decides every part
   of the result that rests on the processor, its page protection and
   exceptions, timing, the BIOS, or the emulated devices and what their
   drivers read from them (a write to a read-only page, the memory
   Windows finds, a display mode, for example). Probe those parts in
   86Box or on a real PC; this probe isn't evidence for them.
4. The vendor's documentation, cited by document and section, such as
   IBM's VGA technical reference or Microsoft's API reference. Ralf
   Brown's Interrupt List counts as documentation for what a call takes
   and returns. A side effect that no documentation lists needs a probe.
   Where the documentation and a probe disagree, the probe wins, except
   on a part that rust-dos decides in a probe of the third kind.

These aren't evidence. They tell you what to probe:

- another emulator's or reimplementation's source, such as DOSBox's,
  Wine's or ReactOS's, or a free BIOS such as SeaBIOS or the LGPL
  VGABIOS, which QEMU and Bochs run in place of a real one. Its
  behaviour is often right, but it may have been tuned to make one game
  work;
- assembly, a register dump or a quote with no named source;
- the emulator's own behaviour, or a test that checks it.

## BIOS probes

`tools/bios_probe.py` runs a probe on five vendors' VGA BIOSes at once
(IBM, Tseng Labs, Cirrus Logic, Trident and Paradise), each on an AMI
286 board in 86Box, and on a rust-dos build, and prints what each one
left. A probe is a boot sector, so no DOS runs under it: it sees the
BIOS alone. A run takes about half a minute and needs no input.

### Setting up, once

- NASM, on `PATH` or given with `--nasm`: from https://www.nasm.us/ or
  the system's package manager.
- 86Box and its ROM set, of the same version: the program from
  https://github.com/86Box/86Box/releases and the ROMs from
  https://github.com/86Box/roms/releases. Unpack the ROM set so that
  its folders (`machines`, `video` and the others) are in a folder named
  `roms` beside the program. Set `RUST_DOS_86BOX` to the program's path,
  or give it with `--86box`.

The script has been used with 86Box 6.0 on Windows. It writes each
machine's configuration and CMOS itself, so 86Box needs no setting up.

### Writing one

1. Copy `tools/bios_probe/template.asm` to
   `fixtures/probe-<name>/<name>.asm`. `boot.inc` (beside the template)
   loads it and gives it the result buffer, the `finish` that writes the
   results back, and macros to set and read the VGA's indexed registers.
   Its header says what the probe can rely on and what the macros
   clobber.
2. For each call, set everything the call could change and the probe can
   read back to values that no BIOS would choose, make the call, and
   store what it left with `stosb`. For the VGA, that is the sequencer's
   and graphics controller's registers and their index registers.
   Give every test the same number of bytes.
3. Make every call that the change touches, and the calls that do the
   same kind of work and are likely to share the BIOS's code. For INT 10h
   text in a graphics mode, that is AH=09h, 0Ah and 0Eh, the scroll
   (AH=06h, 07h) and the pixels (AH=0Ch). Call each in every mode the
   change covers, and with every argument the emulator handles, such as a
   page in BH that isn't the one on the screen.
4. Run it, with a build of the branch or of main (on Windows with
   `SDL3.dll` beside it or on `PATH`), under the run lock taken shared,
   as every emulator run is (AGENTS.md, "The run lock"). rust-dos takes
   the lock by itself, but 86Box doesn't:

   ```
   rust-dos-lock shared --name bios-probe-<name> -- \
       python tools/bios_probe.py fixtures/probe-<name>/<name>.asm \
       --rust-dos path/to/rust-dos.exe --record N \
       --out fixtures/probe-<name>/results.txt
   ```

   N is the bytes each test stores. The table gives each machine's bytes,
   one test a line, and marks the tests where rust-dos differs from
   every real BIOS.

A machine listed with "no results" didn't write them before
`--timeout`, or its program ended first. Run it again alone with
`--keep`, which prints the work folder with each machine's
configuration and image. For an 86Box machine, give `--cards <card>`
and look at its window: "L" means the probe's code didn't load, "E" and
two hex digits that writing the results failed with that INT 13h
status, and "K00" that they were written. For rust-dos, give
`--no-86box`, then run `rust-dos run -d <work folder>/rust-dos BOOT
probe.img` yourself to see what it prints on its standard error, which
the script discards. A rust-dos that exits at once on Windows is
usually missing `SDL3.dll`.

The code has to run on a 286: NASM refuses 80386 instructions, since
`boot.inc` says `cpu 286`. A register that can't be read back, such as
the EGA's, is checked through its effect: draw after the call and read
the pixels back, as the probe in `fixtures/probe-vga-int10-registers/`
does for the page.

### Reading the results

- Where the five BIOSes agree, rust-dos does what they do.
- Where they differ, programs of their time couldn't rely on either
  behaviour. Follow IBM's BIOS, unless the program the work is for needs
  another one's, and say which in the code's comment and the pull
  request. In #3517, Set/Reset and Enable Set/Reset are such a case.

## DOS and Windows probes

A probe of a DOS or Windows call runs once, in 86Box, on the version
the program the work is for needs: MS-DOS 6.22 or 7.1 for a DOS program,
Windows 98 SE for a Windows program, unless it needs another. One
version is enough.

`tools/guest_probe.py` runs it with no input: it copies a disk image
with the system installed, puts the probe in the copy, starts it from
`WIN.INI` or `AUTOEXEC.BAT`, boots the copy in 86Box on a standard
machine, and reads the probe's log back from the disk. It can run the
same probe on rust-dos at once and print where the two differ.
[guest-probes.md](guest-probes.md) says how to set it up, how to make
the installed image once, how to write a probe and how to run it.
`fixtures/probe-child-popup/` is an example.

Where the probe can't run in 86Box, it runs on real Windows booted
from its own disk image in rust-dos (source 3 above). Boot a copy of
the image with the probe in it. `tools/guest_probe.py --rust-dos`
runs the probe on the built-in Windows instead, the code under test,
so it doesn't serve here. Write the probe as for 86Box, and commit its
log as `results-<system>-rust-dos-booted.txt`, such as
`results-win98se-rust-dos-booted.txt`. Its README says why the probe
couldn't run in 86Box, names the rust-dos commit and the machine's
configuration (card, memory), and says which results rest only on the
system's own code.

## Where it goes

The probe's source and its output go in the pull request, where
[test-resources.md](test-resources.md) says. Its output is the values
the probe read, and nothing copied from the BIOS or the system.

## What the change covers

The change makes the emulator do what the probe showed for every call
it touches, and for the calls that share that behaviour, even the parts
the program the work is for doesn't need. In #3517 that means the
scroll as well as character output, and the graphics controller
registers each one resets, as well as the Map Mask.

A confirmed review finding about those calls is fixed in the same pull
request, including a bug main already had. A finding about a different
call follows AGENTS.md's lifecycle (step 2): an explanation or an
issue.

## In the pull request

- Give each claim about the real system with its source: the probe's
  output in the pull request, or the document and section. Name another
  emulator only as where the lead came from.
- The game check runs on a build of the branch, and is run again after
  each later commit that changes the code it covers. A result from
  another pull request, or from a commit before such a change, doesn't
  count, even for the same change.
- A change to behaviour that programs working on main already rely on
  is in tier 1 of the regression check (AGENTS.md, "Checks in
  proportion to the change") where AGENTS.md lists it there, such as a
  card's setup, and otherwise in tier 2. The program another emulator
  made the same change for is a good candidate, such as Ultima I for
  DOSBox's Map Mask in #3517.
- A run offered as evidence, a game-suite run included, counts only
  when a counter, a log or a probe build shows it reached the changed
  code. "Nothing changed" from a run that never made the call shows
  nothing.
