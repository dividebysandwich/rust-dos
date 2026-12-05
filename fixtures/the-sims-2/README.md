# The Sims 2 (2004)

## Release and setup

The release is the US one of 2004, `Sims2.exe` 1.0.0.932, checked by
the hashes in `files.json`. `--arg game=` is a folder with the game
installed in `PROGRAM FILES\EA GAMES\THE SIMS 2`, used as C: with an
overlay, and `--arg disc=` is the cue sheet of disc 1, mounted as a
read-only CD-ROM on D:, which the game needs to start. `files.json`
checks `Sims2.exe`, `ijl15.dll` and the disc image. The game runs on
the built-in Windows 98 SE, through its D3D9.DLL.

## Scene: neighborhood

    python fixtures/run.py fixtures/the-sims-2/neighborhood.plan.json \
        --setup software --exe RUST-DOS --work WORK --name NAME \
        --arg game=INSTALLED --arg disc=CUE

- **What it runs:** `SIMS2.EXE` from power-on. Escape at 40 s and 60 s
  skips the films. At 80 s it clicks Pleasantview on the chooser, and
  at 100 s Play in its dialog. The neighborhood is loaded and shows its
  welcome by 150 s. At 160 s it clicks the welcome's tick, and at
  180 s it holds the right arrow for 1.5 s, which moves the camera over
  the trees east of the town. Stops at 20, 40, 60, 80, 100, 130, 160,
  170, 180, 185 and 190 s.
- **Setups:** `software.conf` and `opengl.conf`, the same settings: the
  built-in Windows 98 SE, a ToadForce, `pentium_iii`, 256 MB. The
  `software` setup draws the ToadForce in software and `opengl` with
  the OpenGL renderer, which each checks at every stop. 300000 cycles,
  from 2004-09-15 12:00:00.
- **What it reaches:** the neighborhood view, whose terrain is drawn in
  passes at an equal depth test, with texture matrices, and whose
  trees and houses have shadows of `A8` textures (#3156).
- **Limits:** it doesn't enter a lot.

### Results

RESULTS
