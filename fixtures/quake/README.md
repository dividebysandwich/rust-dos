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
  recompiler. From 8 to 10 s the control word was 0C7Fh in 123 of 154
  looks 13 ms apart: sums chopped to 24 bits, which the recompiler has
  inline. It was 037Fh in most of the others: sums at 64 bits, which it
  hands to its routine.
- **Limits:** the stops are at fixed emulated times, with no waits.
  `-nocdaudio` keeps the game from stopping at a "Press a key" notice
  without a CD.

## Scene: large-modes

    python fixtures/run.py fixtures/quake/large-modes.plan.json \
        --setup vesa-1280x1024 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** the `timedemo` scene's demo in a larger VESA mode,
  which `+vid_mode` picks by its place in the game's own list. Stops at 12
  and 20 s. 300000 cycles, from 1999-06-01 12:00:00.
- **Setups:** `vesa-1280x1024`, mode 107h, which `machine=svga` lists
  without a setting, and `vesa-1280x720`, a size that `extra_vesa_modes` adds.
- **What it reaches:** the game asks the VESA BIOS for all its modes, and
  offers those of 256 colours up to 1280x1024, the largest its renderer
  draws. The added ones come after the others, so the numbers of those
  before them stay.

Expected on Windows without a window, as the commit "Evidence pass: the
protected-mode routines reach every mode's banks" gave it:

| Setup | Stop (ms) | Decoded RGBA XXH3-128 | Guest instructions |
|---|---|---|---|
| `vesa-1280x1024` | 12000 | `ff571f069f34589f5be875f52d18bf08` | 2,236,406,832 |
| `vesa-1280x1024` | 20000 | `261d0dd909a203e4c939d48b5a8627f8` | 3,865,491,861 |
| `vesa-1280x720` | 12000 | `0bc573772bd3d0e5ed8deadd19a4d96c` | 2,456,226,786 |
| `vesa-1280x720` | 20000 | `f4914f44d87b0d25d84a0f2fc8c0cf53` | 4,216,213,635 |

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

## Scene: mouse-joystick

    python fixtures/run.py fixtures/quake/mouse-joystick.plan.json \
        --setup mouse-joystick --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- `mouse-joystick.conf`: as `svga.conf`, with `joysticktype=mouse`. The
  autoexec runs `QUAKE.EXE -nocdaudio -nosound +sensitivity 0 +joystick
  1 +map start`, so the mouse steers only as the joystick. The files are
  in `mouse-joystick.files.json`.
- **What it does:** it answers the game's three calibration prompts,
  each awaited by its picture, with the pointer in the middle and in two
  corners. At 320x200 (`200-lines-*`), then at 640x480 after `vid_mode
  12` (`480-lines-*`), it leaves the pointer in the middle for 3 s, then
  has it near the left edge and near the upper edge for 1 s each, with
  2 s in the middle after each.
- **What it reaches:** the game port's reads of the mouse as a joystick
  (`Bus::mouse_stick`), in a mode with 200 lines and in one with 480.
- **What to see:** the view moves while the pointer is near an edge and
  rests while it is in the middle. So `*-left-held` is the picture of
  `*-left-middle`, and `*-up-held` that of `*-up-middle`. A build whose
  stick is all the way back below line 200 (#5677) shows this only for
  the 200-line stops: at 640x480 the view tilts up to the ceiling with
  the pointer in the middle, and each of the 480-line pictures differs
  from the others.
- **Limits:** the game takes the stick as pushed only from halfway to
  an edge, so smaller errors of the middle don't show.
