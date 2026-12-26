# Team Apache (CD)

## Release and setup

The European rerelease of the 1998 game by Simis and Mindscape, in
English. The game's version is unknown, and no patch was found. The
disc's setup installed it on the emulator's built-in Windows 98 SE
(Typical, the default folder), into
`C:\Program Files\Mindscape\Team Apache`. `files.json` has the XXH3-128 of
the launcher, the programs and the data files, of the `REGISTRY.REG` that
the setup left at the root of C:, and of the disc's image. It also says
that `apexe.dat`, the launcher's choice of a driver, isn't there yet.

- `--arg game=DIR` is that C: drive, as the setup left it, before the
  game was first started. The run puts an overlay on it.
- `--arg disc=FILE` is the disc's image, which is D:.

## Scene: crash

    python fixtures/run.py fixtures/team-apache/crash.plan.json \
        --setup voodoo3-sw --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `LAUNCHER.EXE` from `[autoexec]`. A click at 8 s
  starts the game, and the plan waits for its 640 by 480 mode (`film`).
  Esc at `film`+8, +11 and +14 s skips the films. Clicks pick Instant
  Action at `film`+24 s and Latvia at `film`+29 s. E starts the engines at
  `film`+49 s, `=` raises the throttle, and 8 on the number pad noses the
  helicopter down. F5 shows it from outside at `film`+70 s. It hits the
  ground at about `film`+98 s, and the last stop is at `film`+116 s.
- **Setups:** `voodoo3-sw` and `voodoo3-gl` have a Voodoo3 drawn in
  software and with OpenGL, `toadforce-sw` and `toadforce-gl` a ToadForce.
  Each run checks its renderer at every stop. All have the built-in
  Windows 98 SE, `pentium_ii` and 128 MB, and 200000 cycles, from
  1998-07-14 12:00:00.
- **What it reaches:** smoke and fire made of dozens of faint `ONE`/`ONE`
  layers on a 16-bit target, through the Direct3D HAL. Each layer adds
  less than a step of 5-6-5 in most pixels, so an error in the dithering
  or in how a blend reads the target adds up to a false colour (#2090).
- **What to look at:** the `crash` shots. The smoke is white and the fire
  orange. Main at a630c71d4 shows a rainbow on the Voodoo3.
- **Limits:** the input after `film` comes at fixed times, since the game
  stays in one mode from there on. The mission isn't flown.

