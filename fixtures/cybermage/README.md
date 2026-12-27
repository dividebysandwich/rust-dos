# CyberMage: Darklight Awakening (1996)

## Release and setup

The CD release, version 1.01F, a DOS/4GW game, installed from its CD with
SVGA (VESA) 640x480, a Sound Blaster 16 and General MIDI. `files.json` has
the XXH3-128 of its programs, its batch file, its paths and the disc.

- `--arg game=DIR` is the folder with the install's `CM` folder in it: C:
  in the machine, with an overlay.
- `--arg disc=FILE` is the CD's CUE sheet, which is D:.

`svga.conf` leaves everything else at the defaults.

## Scene: new-game

    python fixtures/run.py fixtures/cybermage/new-game.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `CM.BAT` from power-on. Escape at 20 s ends the intro,
  Enter at 36 s takes New from the main menu, and the first level loads
  and is on the screen at 40 s. 100000 cycles, from 1999-06-01 12:00:00.
- **What it is for:** the load of a level from the main menu, which spins
  without halting. At `cycles=auto` the menu runs near the host's top
  speed, the load's first frames run far slower an instruction, and the
  sound ran dry (#2781). That needs a live run, with the same input at the
  same times. The deterministic run shows that the plan gets there.
- **Limits:** the input is at fixed times, with no waits. The game waits
  at the menu, and its intro is minutes long.

### Results

Build: main at c6dd803e1.

| Stop (ms) | Instructions | Shot | XXH3-128 of its RGB pixels |
| --- | --- | --- | --- |
| 20000 | 1523191715 | intro | `c5c84b53b8e272849610037ad12f7f59` |
| 28000 | 1710151762 | menu | `f879042a0d6c82fdc902ac1dc40692fb` |
| 36000 | 1877737732 | | |
| 40000 | 2180998996 | level | `cdb94304250adfac3bec6f1c05ce33e5` |
| 56000 | 3440268512 | play | `4a8871baf92cef07b5d5fce9fd60b363` |
