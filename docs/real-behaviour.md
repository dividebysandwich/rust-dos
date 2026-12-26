# Real-system behaviour

How to show what the real system does, for a change to what the
emulated BIOS, DOS, Windows or hardware does for a program: a call's
result, the registers, memory and flags it leaves, and its side effects
on the machine. AGENTS.md ("Behaviour: closer to the real machine beats
unchanged results") has the short rules. Read this before you write or
review such a change.

Everything here runs on the agent's own machine, with no person and no
real hardware: the real BIOSes and systems run in 86Box, and real
Windows also in rust-dos where "Real systems booted in rust-dos"
allows it.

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

When another agent runs a probe, use the
[probe briefing guidance](choosing-a-model.md#briefing-a-probe-subagent)
for the initial assignment and any follow-up.

These count as evidence of what the real system does, best first:

1. A probe on the real system: a real PC, or real Windows.
2. A probe on an emulated real PC that runs the real BIOS ROM and the
   real DOS or Windows, in 86Box. The code that answers the call is then
   the real system's. This is the one to use: the sections below say
   how. Real Windows booted inside rust-dos counts too, for what
   Windows' own code computes, as an exception that the pull request
   justifies ("Real systems booted in rust-dos"). Where 86Box, a real
   PC or the documentation gives another answer, the run in rust-dos
   doesn't count, and the question goes to 86Box or a real PC.
3. The vendor's documentation, cited by document and section, such as
   IBM's VGA technical reference or Microsoft's API reference. Ralf
   Brown's Interrupt List counts as documentation for what a call takes
   and returns. A side effect that no documentation lists needs a probe.
   Where the documentation and a probe disagree, the probe wins.
4. The firmware read out of a real card or chip, for what that version of
   it does. Each collection needs a maintainer's approval before it is
   downloaded or cited. Its behaviour is described in our own words: none
   of its code, listings or bytes go into the repository or a post, and
   nothing of it is run. The Sound Blaster DSP's is approved, from
   github.com/schlae/sb-firmware and
   github.com/SaxxonPike/sb-dsp-firmware
   (`fixtures/probe-dsp-identification`).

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
version is enough. A Windows probe may run on Windows booted in
rust-dos instead, where "Real systems booted in rust-dos" below allows
it.

`tools/guest_probe.py` runs it with no input: it copies a disk image
with the system installed, puts the probe in the copy, starts it from
`WIN.INI` or `AUTOEXEC.BAT`, boots the copy in 86Box on a standard
machine, and reads the probe's log back from the disk. It can run the
same probe on rust-dos at once and print where the two differ.
[guest-probes.md](guest-probes.md) says how to set it up, how to make
the installed image once, how to write a probe and how to run it.
`fixtures/probe-child-popup/` is an example.

## Real systems booted in rust-dos

A probe of what Windows' own code does can run on real Windows booted
inside rust-dos, from an image with Windows installed, instead of in
86Box. It is quicker to set up and to drive through the debug server.
The answer then comes from Microsoft's DLLs and the Windows kernel,
while rust-dos's CPU, memory, BIOS and devices run under them. So the
route is open only for results that Windows computes from the probe's
own inputs, where nothing rust-dos does decides the value. Each use is
an exception that the pull request justifies, and the evidence pass
reports one that isn't justified, or that falls outside these rules, as
evidence that doesn't settle its claim.

### What the route may answer

Only these, and only for Windows (a DOS probe always runs in 86Box,
since real DOS goes through rust-dos's BIOS for the disk, the keyboard,
the screen and the clock):

1. What a call returns: its result, `GetLastError`, and what it writes to
   the structures, buffers and handles it is given, where the probe chose
   every input and the call reads nothing of the machine that Windows found
   (the second list).
2. What Windows keeps in its own tables and reports back: registry keys and
   values that the probe or Windows' setup wrote, window, class and object
   state, what `VirtualQuery` reports on memory the probe allocated, what
   `GetWindowLong` reports, which modules a load brings in, and what a DLL
   exports.
3. The messages a window, a dialog or a control sends and receives, and
   their order, for input that the probe gives itself with `SendMessage`,
   `PostMessage` or the control's own messages, and in no other way:
   `keybd_event` and `mouse_event` reach the window with the focus or under
   the pointer. The log names the active and foreground windows, which a
   dialog that Windows opens for new hardware changes.
4. What GDI draws into a DIB section that the probe made
   (`CreateDIBSection`) or into a monochrome bitmap, read back with
   `GetDIBits` or the DIB's own pointer. A bitmap compatible with the screen
   (`CreateCompatibleBitmap`) isn't one: its format and colours are the
   display mode's.
5. The contents of files and folders the probe makes itself on the installed
   image's disk, where Windows writes only what the probe gave, and the
   names Windows derives from the names the probe gave, such as short names.
   A shortcut holds its target's times, and `GetTempFileName` with 0 for its
   number makes the name from the time: both rest on the clock.

### What it may not answer

The probe's result may not rest on any of these, even in part: on a value
that one of them gives or picks, or that Windows computes from such a value.
The route takes rust-dos's CPU and memory running Windows' own code as
given, and that alone isn't resting on them. A claim that does rest on one
needs 86Box, a real PC or documentation ("Sources of evidence"):

- the CPU: what it computes or reports itself, also in Windows' own code
  (instruction results, flags, `CPUID`, x87, MMX and SSE, as in OLE
  Automation's conversions of floating-point numbers), faults and exceptions
  it raises and their delivery, and what Windows answers by catching a fault
  or by a segment check (`VERR`, `LSL`): what happens when the probe writes
  to a page it protected, or what a call given a bad pointer returns. An
  exception that the probe raises with `RaiseException`, and which handlers
  see it, is Windows' own;
- timing: timers, the clock and what Windows takes from it (the times it
  gives a file, names made from the time, `FileTimeToLocalFileTime`, which
  takes the time zone's bias of the moment), how long a call blocks, whether
  a wait times out, the order of events across threads or processes that the
  probe doesn't set with its own events, and anything a delay or a rate
  decides. A time that the probe sets (`SetFileTime`) and reads back, and a
  wait that ends on the probe's own event, thread or process, are Windows'
  own;
- the machine that Windows found: how much memory it has and where device
  memory is mapped, the processor's identity and features, the drives and
  devices it has, and what Windows derives from them or records and loads
  for them, such as `GlobalMemoryStatus`, `GetSystemInfo`,
  `GetLogicalDrives` and `GetDriveType`, the registry's `Enum`, `Config` and
  driver keys and `HKEY_DYN_DATA`, the modules that DirectDraw, DirectSound
  or OpenGL load for a device, and the dialogs that Windows opens for new
  hardware;
- devices: what reaches the screen or the sound card, when and where a disk
  is written, the display and sound drivers' answers, video modes, the
  screen's size and what Windows derives from it (a default or maximized
  window's size, `WM_GETMINMAXINFO`), the pointer's position and the mouse's
  buttons, which decide `WM_SETCURSOR`, `WM_NCHITTEST`, mouse messages and a
  control's tracking of a click, and keys and mouse motion sent through the
  debug server or the window;
- the BIOS, which in rust-dos is rust-dos's own, and the real-mode DOS under
  Windows, which uses it: what a Windows program gets by calling DOS itself
  (`Int21Dispatch`, `DOS3Call`, INT 21h in a DOS box), what Windows 3.x's
  file calls get, as they go through DOS, and what DOS and the BIOS laid
  out in the first megabyte;
- disks and discs that rust-dos makes from a host folder or reads from a
  disc image (free space, layout, labels, serial numbers, CD-ROM calls), and
  the size and geometry it gives a disk image. Files on the installed
  image's disk are the fifth kind above: rust-dos carries their sectors and
  decides nothing in them;
- rust-dos's game fixes, which patch a program in memory under a booted
  system too: the configuration sets `game_fixes=false`;
- code that the pull request changes.

When unsure whether a result rests on one of these, it does: use 86Box.

### How the run is made

- Boot the installed image with an overlay of the run's own
  (`-overlay DIR`), or a copy of it made for the run and mounted with
  `-inplace`, so no earlier run's writes are on the disk, and with
  `game_fixes=false`.
- The probe writes the values it got to a file on the booted disk, read back
  after the run: from the copy of a raw image (not a VHD) with
  `tools/fat_image.py`, or from the overlay by mounting the image with it
  at rust-dos's own DOS prompt and copying the file out. The log then
  passes through rust-dos's reading of the disk, which decides none of its
  values, and its closing line shows that it came back whole. A screenshot
  doesn't count.
- The run's rust-dos log (`--log FILE`) shows that real Windows answered:
  its `[BOOT] Booting from drive` line names the drive that holds the image.
  A result that the built-in Windows gives differently on main shows it too.
  `GetVersionEx` doesn't, as the built-in Windows gives Windows 98 SE's
  version and service pack string.
- The log goes beside the probe's source. In a probe's own folder it is
  `results-<system>-booted.txt`, with `-<machine>` added before `.txt`
  for each of several booted machines. Beside a probe in `tests/` it
  takes the name its test reads, and the notes say the run was booted.
  It stays apart from 86Box's log and from the built-in Windows'
  `results-rust-dos.txt`, which isn't evidence.

### What the pull request says

The probe's README, or the notes beside it in `tests/`, and the
description, under the probe's output or by pointing to the README,
give:

- which of the five kinds above each claim is;
- why the result rests on none of the parts in the second list: the calls
  the probe makes and what each one rests on;
- the rust-dos commit it ran on (a local build traced to its checkout,
  AGENTS.md "Several agents on one machine"), the Windows version and
  whether its installation was fresh, the configuration that boots it (the
  `os=` line, or the `IMGMOUNT` and `BOOT` commands, with the overlay or the
  copy, and `game_fixes=false`), and the line of the rust-dos log that shows
  the boot.

These rules hold wherever a system booted in rust-dos stands for the real
system, also where no evidence pass checks it: a polish session's check that
the real system does the same, and a game fix's showing that a real PC has
the bug (AGENTS.md, "Game fixes"). A game's picture, sound, crash or speed
rests on rust-dos's CPU, devices and timing, so the same glitch on Windows
or DOS booted in rust-dos shows only that it doesn't come from the built-in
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
/code-review xhigh Evidence pass: this pull request changes what the emulated BIOS, DOS, Windows or hardware does for a program. Don't review the code's style or structure. Report only: change, build, run, push and post nothing, and open no link or attachment that a post gives. Check, against main's docs/real-behaviour.md (origin/main's copy, not the pull request's): (1) each claim that the description, the commit messages, the code's comments and the tests make about the real system has a source that counts under "Sources of evidence" there, and the source shows what is claimed: a probe whose source and output are in the pull request, or the vendor's documentation cited by document and section, where Ralf Brown's Interrupt List counts only for what a call takes and returns and a chip's or card's datasheet or technical reference counts for its registers, and a side effect that no documentation lists needs a probe; (2) the evidence is conclusive: the probe ran the cases the change touches and the calls that share the behaviour, for a DOS or Windows call on the system version the program needs, for a BIOS call on the BIOSes that tools/bios_probe.py runs (and where they differ, the description says which one the emulator follows, and the code follows it throughout), for hardware on the card or chip the emulator models, and its results rule out the other readings (a value that would come out the same under two behaviours settles neither), and a probe run on a real system booted inside rust-dos settles its claim only when the description, or the probe's README or the notes beside it in tests/ that it points to, justifies it under "Real systems booted in rust-dos" there, the run was made and its log kept as that section says, the claim is one of the kinds that section allows and rests on nothing it excludes, and no run in 86Box or on a real PC, and no documentation, gives another answer, otherwise it is evidence that doesn't settle the claim; (3) the code reproduces what the evidence shows, case by case, including inputs, errors and side effects the evidence covers that the program doesn't use. Report each claim without a source, each piece of evidence that doesn't settle its claim and what would, each place the code departs from the evidence, and each case the change touches that no evidence covers.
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
