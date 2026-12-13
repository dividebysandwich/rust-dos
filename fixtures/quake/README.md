# Quake (1996)

## Release and setup

The DOS `QUAKE.EXE` of version 1.08, from GOG's Quake. `files.json` has
the XXH3-128 of `QUAKE.EXE`, `CWSDPMI.EXE` and `Id1`'s two pak files.

- `--arg game=DIR` is the game's folder, with `QUAKE.EXE`,
  `CWSDPMI.EXE` and `Id1`. It is C:, under an overlay.

## Scene: timedemo

    python fixtures/run.py fixtures/quake/timedemo.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `QUAKE.EXE -nocdaudio +timedemo demo1` from
  `[autoexec]`, at 320x200 in VESA mode. The demo is playing at 5 s
  and has ended by 35 s, with its 969 frames and their rate on the
  console. The plan has no input. Stops every 5 s from 5 to 120 s.
- **Setup:** `svga.conf`, a Pentium with 32 MB, a Sound Blaster 16 and
  no Gravis UltraSound. 100000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the software renderer's x87 code, on the
  recompiler: sums of the FPU stack under a control word whose
  precision is neither 24 nor 53 bits, which the recompiler hands to
  its routine.
- **Limits:** the stops are at fixed emulated times, with no waits.
  `-nocdaudio` keeps the game from stopping at a "Press a key" notice
  without a CD.
