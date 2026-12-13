# Quake (1996), for DOS

`QUAKE.EXE` of GOG's Quake, run under DOS with CWSDPMI. `files.json` has
the XXH3-128 of the program, the DPMI host, the two PAK files and the
disc image.

- `--arg game=DIR` is the installed game's folder, with `quake.exe` and
  `Id1` at its top, mounted as C: with an overlay.
- `--arg disc=FILE` is the game's CUE sheet (`game.cue`), D:.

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
