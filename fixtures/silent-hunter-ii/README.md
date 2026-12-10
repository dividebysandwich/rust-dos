# Silent Hunter II

## Release and setup

The US CD of 2001, `Readme.txt` version 1.00.06, installed with the
CD's `SETUP.EXE` run from D: (Maximum Install, the default folder
`C:\Program Files\SSI\Silent Hunter II`), with QuickTime 5 from the CD
(Recommended) and DirectX declined. The game was then started once:
its hardware dialog (Primary Display Driver, 640x480 High Color, the
primary sound driver) was confirmed with OK, and Configuration,
Graphics set the display mode to 800x600x32 with the other settings
left as they were (bump mapping on). `files.json` has the XXH3-128 of
`Shell\SH2.exe`, `Sim\Sim.exe` and the disc image. The settings aren't
checked, so another install can give other results.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\SSI\Silent Hunter II`, `WINDOWS` and `REGISTRY.REG`. It is C:
  in the machine, with an overlay.
- `--arg disc=FILE` is the disc's image (`.iso`, the data track), D:.

## Scene: sea

    python fixtures/run.py fixtures/silent-hunter-ii/sea.plan.json \
        --setup software --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SH2.EXE` from its `Shell` folder, from power-on.
  Escape at 40 s ends the opening film, then Single Mission at 70 s,
  Start a New Mission at 90 s, Training 3 at 110 s and Play at 115 s.
  The mission starts paused at the binoculars; OK at 180 s, F9 (the
  bridge) at 185 s and Escape (the results screen) at 195 s. The game's
  pointer follows only the mouse's motion, so each click moves it far
  up and left first, then by the click's position.
- **Setups:** `software.conf` and `opengl.conf`, the same machine: the
  built-in Windows 98 SE, a ToadForce, `pentium_iii`, 256 MB. The
  `software` setup draws in software, `opengl` with OpenGL, each
  checked at every stop. 150000 cycles, from 2001-11-01 12:00:00.
- **What it reaches:** the bridge at dawn at 195 s and the results
  screen over the sea at 205 s. The game draws the sea with
  `BUMPENVMAP` on stage 0 and a `V8U8` texture under a linear filter
  (#3784): with the offsets filtered as unsigned bytes, the sea has
  white speckles and dark outlines.
- **Limits:** the input is at fixed times, with no waits.
