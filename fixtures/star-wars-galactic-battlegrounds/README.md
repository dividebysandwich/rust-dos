# Star Wars: Galactic Battlegrounds (2001)

## Release and setup

The two-CD release, installed on the built-in Windows 98 SE with its own
setup. `files.json` has the XXH3-128 of `Battlegrounds.exe`, the
install's `REGISTRY.REG` and both discs, and checks that the install has
no `WINDOWS/SYSTEM.INI`.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Program Files` and `REGISTRY.REG`. It is C: in the machine, with an
  overlay.
- `--arg disc2=FILE` and `--arg disc1=FILE` are the CUE sheets of the
  two CDs, D:'s list, disc 2 first, as the game wants it at start.

`toadforce.conf`: the built-in Windows 98 SE, the ToadForce drawn in
software (checked at every stop), `pentium_ii`, 128 MB, 150000 cycles,
from 2001-12-01 12:00:00. `[autoexec]` starts `BATTLE~1.EXE`.

## Scene: start-films

    python fixtures/run.py fixtures/star-wars-galactic-battlegrounds/start-films.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc2=FILE --arg disc1=FILE

- **What it runs:** the game from power-on, with no input. Stops every
  10 s from 10 to 90 s.
- **What it reaches:** the intro films through `MCIWndCreateA`, up to
  60 s, and the main menu at 800x600 from 70 s. Before the films the
  game asks `ICInfo(vidc, iv50)`, Indeo 5, by FourCC (#3878).
- **Limits:** no input.

### Results

Builds: main at d07109b7a and 01f90a664 (#3878) gave the same pictures,
named answers and audio peaks at all nine stops, through `compare.py`.

## Scene: battle

    python fixtures/run.py fixtures/star-wars-galactic-battlegrounds/battle.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc2=FILE --arg disc1=FILE

- **What it runs:** the game from power-on, through the films. The plan
  opens Single Player, names the player `abc`, and starts the first
  mission of Darth Vader's campaign, on Easy. It selects the army at
  130 s and sends it into the Rebels' outposts at 133, 160 and 180 s.
- **What it reaches:** the fight, with shots, falling men and burning
  buildings, from 160 to 220 s.
- **What it is for:** the sound under `cycles=auto` in a battle (#2796),
  which needs a live run, with the same input at the same times. The
  deterministic run shows that the plan gets there.
- **Limits:** the input is at fixed times, with no waits. The game waits
  at each menu and at the objectives.

### Results

Build: main at c6dd803e1.

| Stop (ms) | Instructions | Shot | XXH3-128 of its RGB pixels |
| --- | --- | --- | --- |
| 72000 | 724620122 | menu | `3c9aadbd277eec0d5ab64ae3e32b1e55` |
| 78000 | 1621668466 | | |
| 84000 | 2506272663 | | |
| 89000 | 3215449666 | | |
| 94000 | 3923857448 | | |
| 100000 | 4820214018 | | |
| 112000 | 6605044733 | story | `a4a4c0171822e6446a6211b9446714cb` |
| 125000 | 6747746634 | objectives | `c7414cdcffae59dbeca6dbad011ff129` |
| 130000 | 7333267857 | army | `d04445f3ab49dc18470ff54cb5e36da2` |
| 133000 | 7725593256 | | |
| 160000 | 10958052329 | fight | `62938ff9c8755bd5eb7b8f70614d282d` |
| 180000 | 13660513330 | b180 | `bf3142ab91f154673673c44f92a92c70` |
| 200000 | 16330829753 | b200 | `7e690dbb48544b804d29bec9b116b588` |
| 220000 | 18988227356 | b220 | `c7ca293f4c442d6af41d49cbb37e685a` |
