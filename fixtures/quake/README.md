# Quake (1996), for DOS

`QUAKE.EXE` of GOG's Quake, run under DOS with CWSDPMI. `files.json` has
the XXH3-128 of the program, the DPMI host, the two PAK files and the
disc image.

- `--arg game=DIR` is the installed game's folder, with `quake.exe` and
  `Id1` at its top, mounted as C: with an overlay.
- `--arg disc=FILE` is the game's CUE sheet (`game.cue`), D:. The
  `timedemo` scene runs with `-nocdaudio` and takes no disc: its own
  `timedemo.files.json` lists the others.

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
  recompiler. The control word is 0C7Fh for most of the demo (in 123 of
  154 looks 13 ms apart from 8 to 10 s): sums chopped to 24 bits, which
  the recompiler has inline. It is 037Fh for most of the rest: sums at
  64 bits, which it hands to its routine.
- **Limits:** the stops are at fixed emulated times, with no waits.
  `-nocdaudio` keeps the game from stopping at a "Press a key" notice
  without a CD.

## Scene: timedemo-toadforce

    python fixtures/run.py fixtures/quake/timedemo-toadforce.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- `toadforce.conf`: DOS on the ToadForce, Pentium, 32 MB, Sound Blaster
  16. The autoexec runs `QUAKE.EXE +timedemo demo1`. 100000 cycles from
  1999-06-01 12:00:00, a stop every 5 s to 30 s, no input.
- What it reaches: Quake's default mode, 320x200 in mode 13h
  (`video.mode` 19), drawn through the A0000 window, the ToadForce's
  VGA path. The answers have `/api/stats`' `instructions`, which shows
  any change in what video memory's writes are charged.

## Scene: timedemo-toadforce, setup toadforce-lfb

    python fixtures/run.py fixtures/quake/timedemo-toadforce.plan.json \
        --setup toadforce-lfb --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- `toadforce-lfb.conf`: as `toadforce.conf`, with a Pentium II, and
  the autoexec runs `QUAKE.EXE +vid_mode 12 +timedemo demo1`.
- What it reaches: VESA mode 101h, 640x480 at 8 bits, drawn into the
  ToadForce's linear frame buffer (`video.vbe.lfb` true) by a DOS
  program on a Pentium II, with no program of the built-in Windows
  running. The ToadForce charges these writes one AGP clock each, as
  the Voodoo3: they aren't write-combined, and the Fast Writes rate
  needs a Pentium III as well.
