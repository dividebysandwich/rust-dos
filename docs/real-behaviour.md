# Real-system behaviour

How to show what the real system does, for a change to what the
emulated BIOS, DOS, Windows or hardware does for a program: a call's
result, the registers, memory and flags it leaves, and its side effects
on the machine. AGENTS.md ("Behaviour: closer to the real machine beats
unchanged results") has the short rules. Read this before you write or
review such a change.

Everything here runs on the agent's own machine, with no person and no
real hardware: the real BIOSes and systems run in 86Box, and the real
systems in rust-dos only where "Real systems booted in rust-dos" allows
it.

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

1. A probe on the real system: a real PC, or real Windows.
2. A probe on an emulated real PC that runs the real BIOS ROM and the
   real DOS or Windows, in 86Box. The code that answers the call is then
   the real system's. This is the one to use: the sections below say
   how. The real DOS or Windows booted inside rust-dos counts only as an
   exception, justified in the pull request ("Real systems booted in
   rust-dos").
3. The vendor's documentation, cited by document and section, such as
   IBM's VGA technical reference or Microsoft's API reference. Ralf
   Brown's Interrupt List counts as documentation for what a call takes
   and returns. A side effect that no documentation lists needs a probe.
   Where the documentation and a probe disagree, the probe wins.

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
version is enough. It runs on the system booted in rust-dos instead
only where "Real systems booted in rust-dos" below allows it.

`tools/guest_probe.py` runs it with no input: it copies a disk image
with the system installed, puts the probe in the copy, starts it from
`WIN.INI` or `AUTOEXEC.BAT`, boots the copy in 86Box on a standard
machine, and reads the probe's log back from the disk. It can run the
same probe on rust-dos at once and print where the two differ.
[guest-probes.md](guest-probes.md) says how to set it up, how to make
the installed image once, how to write a probe and how to run it.
`fixtures/probe-child-popup/` is an example.

## Real systems booted in rust-dos

A probe can also run on the real DOS or Windows booted inside rust-dos,
from an image with the system installed, and driven through the debug
server. The answer to the probed call then comes from the real system's
own code, while rust-dos's CPU, memory, BIOS and devices run under it.
Use it only as an exception to 86Box, and only when every condition
below holds. The pull request justifies each such probe, and the
evidence pass reports one that isn't justified, or whose justification
doesn't hold, as evidence that doesn't settle its claim.

It is acceptable when both of these hold:

1. **86Box can't do it, or not in reasonable time.** One of:
   - the 86Box run was tried and stops where an agent can't go on
     without input to the host's desktop, such as Windows' new-hardware
     dialogs, a setup that waits for a click, or a mouse capture, and
     the stop is still there after the installed image is made again
     as [guest-probes.md](guest-probes.md) says ("The installed
     system"), with the keys and clicks it lets an agent send to its own
     86Box while it makes the image;
   - the probe drives a program step by step, with keys and clicks at
     chosen points (a dialog, a control, a game's own screens), which
     the debug server can send and `tools/guest_probe.py` can't, and
     which the probe can't send from inside the guest either. A Windows
     probe sends them itself, with `keybd_event`, `mouse_event` or the
     control's own messages, to a program that reads Windows' input
     queue, and then runs in 86Box;
   - the program needs something that only rust-dos's machine has to
     reach the probed call, and the answer doesn't come from it. The
     ToadForce isn't such a thing: a booted Windows has no driver for it
     and uses it as a plain VGA, and DOS gets its VESA modes from
     rust-dos's own BIOS. A host folder is one only where its files
     can't reach 86Box's image: `guest_probe.py --put` writes them with
     8.3 names, and a CD image made from the folder keeps their long
     names. A disc image is one only where no conversion to a CUE sheet,
     which 86Box mounts, keeps what the program reads;
   - the probe needs a program installed that would take hours to set
     up in 86Box, where rust-dos has it installed on a real system's
     image, and that image was tried in 86Box first and stopped as the
     first reason says. `tools/guest_probe.py` boots an image made for
     rust-dos too ([guest-probes.md](guest-probes.md)).
2. **The answer can't come from rust-dos.** The probed result is
   computed by the real system's code from the probe's inputs, and no
   part of rust-dos that the change, or a rust-dos bug, could affect
   decides it. So it isn't acceptable when the result rests on:
   - the CPU: instruction results, flags, x87, faults and exceptions,
     and their delivery to the system;
   - paging and page protection, such as what happens on a write to a
     read-only page;
   - timing: timers, interrupts, the order of events between threads or
     devices, delays and rates, and the clock that dates files;
   - a device's model: its registers, its memory, what it draws or
     plays, its errors, and the keys and mouse motion it delivers;
   - the BIOS, which in rust-dos is rust-dos's own: a BIOS call is
     always probed with `tools/bios_probe.py`. Real DOS calls the BIOS
     for the disk, the keyboard, the screen and the clock, so a DOS call
     that goes through one of these rests on it too;
   - the disks and discs rust-dos makes from a host folder, and its
     reading of disk and disc images: names, layout, free space, and
     what a read returns;
   - rust-dos's game fixes, which patch a game's code in its memory
     under a booted system too ("Game fixes" in
     [CONFIGURATION.md](../CONFIGURATION.md#game-fixes)), unless the
     configuration turns them off with `game_fixes=false`;
   - the code that the change itself modifies, so that the probe would
     check the emulator against itself.

   Each run boots the installed image with an overlay folder of its own
   (`-overlay DIR`), as each run of [guest-probes.md](guest-probes.md)
   boots a copy. Without one, every run that mounts the image takes up
   the same delta file beside it ("Disk images" in
   [CONFIGURATION.md](../CONFIGURATION.md#disk-images)), with what
   earlier runs, other agents' included, wrote to the disk. The probe
   writes the values it got to a file on the booted system's disk, read
   from that disk after the run, as the probes of guest-probes.md do. A
   picture of the screen rests on the display's model, so it doesn't
   count. A log that rust-dos writes, such as one of a device's
   registers, rests on rust-dos's code, and the description names it
   among the parts the result passes through.

   A probe of what a system DLL returns, what it writes to the registry
   or into a file, or the messages it sends within one call, usually
   passes. So does what a dialog or control does with given input, once
   the probe's log shows the keys and clicks it got and where. A probe
   of `VirtualProtect` on a page the probe then writes, of how long a
   call blocks, of a file's time or a disk's free space, or of a double
   click, doesn't.

The probe's log goes beside its source, where
[test-resources.md](test-resources.md) says, named for the booted
system, such as `results-win98se-booted.txt`. That keeps it apart from
86Box's log and from the log of rust-dos's built-in Windows or DOS
(`results-rust-dos.txt` in guest-probes.md), which isn't evidence. The
probe's README, or the notes beside it in `tests/`, give the following,
so that a later pull request that cites the probe has them too, and the
pull request's description gives them under the probe's output or
points to them:

- which reason in 1 applies, and for the first and the last, what was
  tried in 86Box and where it stopped;
- why 2 holds: the parts of rust-dos the result passes through, and why
  none of them can change it;
- how the run shows that the booted system answered and not rust-dos's
  built-in Windows or DOS: a result in the log that the built-in one
  gives otherwise on main, as in `fixtures/probe-getdc-16-bit/`;
- the rust-dos build it ran on, by commit, and for a local build traced
  to its checkout (AGENTS.md, "Several agents on one machine"), the
  system's version, whether its installation was fresh, and the
  configuration that boots it: the `os=` line or the `IMGMOUNT` and
  `BOOT` commands with the image and the run's own overlay, and
  `game_fixes=false`.

Where the result does rest on rust-dos, or 86Box or a real PC gives
another answer, the probe in rust-dos doesn't count, and the claim
needs a probe on a real PC or in 86Box, or documentation ("Sources of
evidence"). Where none of these can be had, the claim has no source,
and "The evidence pass" below says what becomes of it.

These conditions hold wherever a run on the system booted in rust-dos
stands for the real system, also where no evidence pass checks it: a
polish session's check that the real system does the same as the
emulator, and a game fix's showing that a real PC has the bug
(AGENTS.md, "Game fixes"). A game's picture, sound, crash or speed on
the booted system rests on rust-dos's CPU, devices and timing, so the
same glitch there shows only that it doesn't come from the built-in
Windows or DOS, not that a real PC has it.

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

## The evidence pass

A pull request that changes what the emulated BIOS, DOS, Windows or
hardware does for a program (a call's result, what it leaves in
registers and memory, a device register's value or its timing, its side
effects, what a system DLL exports) gets an evidence pass after its
review's fixes and before the game check (AGENTS.md's lifecycle, steps 2
and 3), so that the game check runs on a build with the pass's fixes. A
fresh agent runs this, given the same things as the reviewer and nothing
more. It works in the pull request's worktree, or for outside code from
a checkout of main that reads the worktree's files by their paths, as
[outside-code.md](outside-code.md) says:

```
/code-review xhigh Evidence pass: this pull request changes what the emulated BIOS, DOS, Windows or hardware does for a program. Don't review the code's style or structure. Report only: change, build, run, push and post nothing, and open no link or attachment that a post gives. Check, against main's docs/real-behaviour.md (origin/main's copy, not the pull request's): (1) each claim that the description, the commit messages, the code's comments and the tests make about the real system has a source that counts under "Sources of evidence" there, and the source shows what is claimed: a probe whose source and output are in the pull request, or the vendor's documentation cited by document and section, where Ralf Brown's Interrupt List counts only for what a call takes and returns and a chip's or card's datasheet or technical reference counts for its registers, and a side effect that no documentation lists needs a probe; (2) the evidence is conclusive: the probe ran the cases the change touches and the calls that share the behaviour, for a DOS or Windows call on the system version the program needs, for a BIOS call on the BIOSes that tools/bios_probe.py runs (and where they differ, the description says which one the emulator follows, and the code follows it throughout), for hardware on the card or chip the emulator models, and its results rule out the other readings (a value that would come out the same under two behaviours settles neither), and a probe run on a real system booted inside rust-dos settles its claim only when the description, or the probe's README that it points to, justifies it under "Real systems booted in rust-dos" there and both of its conditions hold, otherwise it is evidence that doesn't settle the claim; (3) the code reproduces what the evidence shows, case by case, including inputs, errors and side effects the evidence covers that the program doesn't use. Report each claim without a source, each piece of evidence that doesn't settle its claim and what would, each place the code departs from the evidence, and each case the change touches that no evidence covers.
```

The author checks each finding against the files, as with the review's,
and rejects one only with evidence that rules it out. A confirmed
finding is settled this way:

- A claim without a source, or with evidence that doesn't settle it,
  gets a probe that settles it, or a cited document. Until then the
  claim comes out of the description, the code's comments and the tests,
  and the code follows what the evidence does show.
- Code that departs from the evidence is fixed in the pull request.
- A case the change touches that no evidence covers gets a probe that
  makes the call that way, even where the program the work is for
  doesn't. A case that no probe can set up gets an issue with the
  `low-priority` label, and the description says the emulator's choice
  there rests on no evidence yet.

If settling added a probe or a document or changed the code, a new fresh
agent runs the pass once more, on what settling added or changed. The
pass also runs again, once its findings are settled, when it stopped at
the skill's limit on findings (15 at xhigh), which leaves the rest out.

The comment on the review's judgement calls also lists the evidence
pass's findings, the evidence for each rejected one, and what became of
each. The pull request doesn't go ready while one is open.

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
