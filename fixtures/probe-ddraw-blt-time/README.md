# How long DirectDraw's blits take on a period PC

This probe is for #834. The built-in DirectDraw's Blt and BltFast took
no emulated time, so a program that blits in a loop with no wait ran as
many blits as the host could do. The probe counts how many a period PC
did in a second, so that the emulator can take the time they took.

`ddblt.c` takes DirectDraw's exclusive mode at 640x480, first at 8 bits
a pixel and then at 16. In each mode it makes the primary surface, a
640x480 off-screen surface in video memory and two in system memory,
logs where each one is (`GetCaps`), and counts calls for one second
each by `timeGetTime`, all with DDBLT_WAIT or DDBLTFAST_WAIT: Blt,
BltFast, color fills and Blt through a source key (of color 0, which
no pixel has once the fills ran), from system memory to the primary,
to video memory and to system memory, from video memory to the primary,
and from the primary to system memory, at 640x480, 320x240, 64x64 and
1x1 (the keyed ones at the first two). Each line gives the count and
the last call's result. It writes `C:\DDBLT.TXT` and quits.

`DDBLT.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder. The XXH3-128 of the program that ran is
`bd968a8de0d63a507b3503a9f84c05a9`; a new build differs in its time
stamp.

## On 86Box

It ran on 86Box 6.0 (build 9001): an `ax6bc` board with a Pentium II
350 (Deschutes, dynamic recompiler), 128 MB, a Voodoo3 3000 PCI
(`voodoo3_3k_pci`) with 3dfx's driver, under Windows 95 OSR2.5, the
machine that GDI's blit times came from (#680). It started from the
StartUp folder. `results-86box-win95.txt` is its output, with LF line
ends.

What it shows, at the period PC's speed:

- **System memory to system memory**, the HEL's copy: 1x1 about 88,500
  a second, 640x480 2,121 at 8 bits and 1,094 at 16, fills as many:
  about 11.3 us a call and 1.5 ns a byte. Through a source key 640x480
  1,462 and 947: 2.2 ns a byte.
- **System memory to video memory**, the primary or not: 640x480 122
  to 136 a second at 8 bits and 84 to 86 at 16: 19 ns a byte at 16
  bits, 22 to 27 at 8, through a key or not. GDI's copies to the
  screen took 18 ns a byte.
- **The primary to system memory:** 640x480 17 a second at 8 bits and
  9 at 16: about 185 ns a byte, read across the bus.
- **Calls that write video memory** took about 100 us more (1x1 about
  9,900 a second), and the times of the card's own work don't hold
  together: a fill of the primary at 640x480 26,500 a second and at 1x1
  300, a BltFast from video memory at 640x480 19,000 a second and at
  1x1 258 to 443, while a Blt of the same copy followed its size
  (640x480 283 and 299 a second, 1x1 9,866 and 9,929). That follows how
  long 86Box's Voodoo3 shows its 2D engine busy, not the size of the
  work, so the emulator doesn't take those times (#2806).
- Three counts of 1 (BltFast and the keyed Blt from system memory to
  the primary, at 640x480) each come first after a run of the card's
  own fills or copies on the primary, and are left out for the same
  reason.

## In rust-dos

    python fixtures/run.py fixtures/probe-ddraw-blt-time/probe.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg probe=DIR

- **What it runs:** `DDBLT.EXE` from power-on, from the folder `DIR`
  that holds it as C:, with an overlay. It writes `DDBLT.TXT` into the
  overlay, which the run keeps. The stops are at 30 and 120 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, `svga_voodoo3`
  drawn in software, `pentium_ii`, 64 MB. 141500 cycles, the speed at
  which the emulated CPU runs a game's code as fast as the period PC
  (`gdi32::draw::PERIOD_CYCLES`), from 1999-06-01 12:00:00.

`results-rust-dos-branch.txt` is the probe's output on #834's branch
at 017741a1 (XXH3-128 of the program
`9c3d73718989503b0810eceae09140d4`), with LF line ends. The runner's
table for that run:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30001443350 | 34380105 | `754966534862a0a6cb48fe5857899452` | `3a5828c3f5b36bef9f8dded29897f2d4` |
| 120000 | 120000000007 | 108523211 | `648221fd8fee1f02ae81cf16f81b7339` | `d325ecfe63b2dcc8c6fdba55ec496935` |

Against 86Box, at 640x480 and 320x240: the copies and fills in system
memory, except the keyed ones at 16 bits, are within 5 % of its counts,
the reads from the primary within 10 %, and the copies to the card at
16 bits within 5 %.
At 8 bits rust-dos runs 20 to 34 % more copies to the card at 640x480,
since it takes 20 ns a byte where 86Box took 22 to 27, and 647 at
320x240 against 86Box's 559 to video memory and 326 to the primary. A
keyed copy in system memory at 16 bits runs 22 % fewer (735 against
947), since rust-dos takes the 8-bit rate of 2.2 ns a byte for it;
86Box's 970 at 320x240 is out of line with its other counts. Blits to
the card at 64x64 and 1x1, and the card's own work, run faster than on
86Box, for the reason above.

`results-rust-dos-main.txt` is main at 19076c3d's output (the program
`b3d0deecaa77e0e2591b43a146d926de`) up to the first test, after which
the run was stopped: on main every blit took no time, so each size ran
about 6,158,000 times in its second, as many as the loop's own
instructions allow, and the 640x480 test alone took the host minutes.
