# Real-system behaviour

How to show what the real system does, for a change to what the
emulated BIOS, DOS, Windows or hardware does for a program: a call's
result, the registers, memory and flags it leaves, and its side effects
on the machine. AGENTS.md ("Behaviour: closer to the real machine beats
unchanged results") has the short rules. Read this before you write or
review such a change.

#3517 is the example used below. 1st Person Pinball drew a box black
because rust-dos's INT 10h character output didn't leave the VGA
sequencer's Map Mask at 0Fh, as DOSBox's does. The first version cited
only DOSBox's source for what the real BIOS does, changed only the Map
Mask, and left the scroll, which is likely to share that side effect,
unchanged without a probe.

## Sources of evidence

These count as evidence of what the real system does, best first:

1. A probe on the real system: a real PC, or real Windows.
2. A probe on an emulated real PC, such as 86Box, that runs the real
   BIOS ROM and the real DOS or Windows. The code that answers the call
   is then the real system's.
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

## Probes

A probe is a small program of our own that makes the call on the real
system and records what it finds. For a change to a call's side
effects:

- Before the call, set everything the call could change and the probe
  can read back to values that the BIOS or system wouldn't choose: for
  the VGA, the sequencer's and graphics controller's registers and their
  index registers. After the call, read all of them back.
- Make every call that the change touches, and the calls that do the
  same kind of work in the real system and are likely to share its code.
  For INT 10h text in a graphics mode, that is AH=09h, 0Ah and 0Eh, the
  scroll (AH=06h, 07h) and the pixel calls (AH=0Ch, 0Dh). Call each in
  every mode the change covers.
- Test every argument the emulator handles, such as a page in BH that
  isn't the page on the screen.
- A register that can't be read back, such as the EGA's, is checked
  through its effect: draw after the call and read the pixels back.

Where vendors or versions could differ, probe at least two and say
which one the emulator follows and why: two VGA BIOSes (IBM's and a
common SVGA card's, such as a Tseng ET4000 or an S3), two DOS versions,
or Windows 95 and 98 where the behaviour could have changed between
them. Follow IBM's BIOS or the Windows version the program needs,
unless probes of more cards show that most cards of the program's time
behave otherwise.

The probe's source and its output go in the pull request, where
[test-resources.md](test-resources.md) says. Its output is the values
the probe read, and nothing copied from the BIOS or the system.

## What the change covers

The change makes the emulator do what the probe showed for every call
it touches, and for the calls that share that behaviour, even the parts
the program the work is for doesn't need. In #3517 that means probing
the scroll and the graphics controller's registers along with the
character output's Map Mask, and fixing each one the probe shows the
BIOS sets.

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
  card's setup, and otherwise in tier 2, as Win32 behaviour would be.
  The program another emulator made the same change for is a good
  candidate, such as Ultima I for DOSBox's Map Mask in #3517.
- A run offered as evidence, a game-suite run included, counts only
  when a counter, a log or a probe build shows it reached the changed
  code. "Nothing changed" from a run that never made the call shows
  nothing.
