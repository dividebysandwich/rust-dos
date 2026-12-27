# MechCommander (1998)

## Release and setup

The CD release, installed with its own setup on the built-in Windows 98
SE. Its version is unknown. `files.json` has the XXH3-128 of the program,
of the install's `REGISTRY.REG` and of the disc.

- `--arg game=DIR` is the installed C: drive's folder, with
  `PROGRAM FILES/FASAINTERACTIVE/MECHCMDR` and `REGISTRY.REG`. It is C:
  in the machine, with an overlay.
- `--arg disc=FILE` is the CD's CUE sheet, which is D:.

`voodoo3.conf`: the built-in Windows 98 SE, `svga_voodoo3`, `pentium_ii`,
128 MB, 640x480.

## Scene: first-mission

    python fixtures/run.py fixtures/mechcommander/first-mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MECHCMDR.EXE` from power-on. Escape at 30 s ends the
  opening film. New Campaign at 36 s loads the campaign, whose briefing
  film Escape ends at 53 s. The plan drags two units into the first force
  group at 59 and 62 s and clicks Begin Mission at 66 s. The mission is on
  the screen by 75 s. 150000 cycles, from 1999-06-01 12:00:00.
- **What it is for:** the campaign's and the mission's load, in which the
  sound ran dry at `cycles=auto` (#1359). That needs a live run, with the
  same input at the same times. The deterministic run shows that the plan
  gets there.
- **Limits:** the input is at fixed times, with no waits. The game waits
  at the menu and at the deployment.

### Results

Build: main at c6dd803e1.

| Stop (ms) | Instructions | Shot | XXH3-128 of its RGB pixels |
| --- | --- | --- | --- |
| 30000 | 758807659 | | |
| 36000 | 852879321 | menu | `3908ecef2c7b2865cfba4ca3921879d2` |
| 53000 | 2349957059 | briefing | `a6f2b2970582ed6e84558c914968498d` |
| 59000 | 2424835215 | | |
| 62000 | 2479993064 | | |
| 66000 | 2547739516 | deployed | `970e06984cdb90f2c32e543309b639e4` |
| 75000 | 3688040780 | mission | `765812f6c61828ecc4cabee9fba5f154` |
| 95000 | 6526034738 | play | `e274afb256f76d763b1168b920f7ce10` |
