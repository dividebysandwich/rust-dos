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
