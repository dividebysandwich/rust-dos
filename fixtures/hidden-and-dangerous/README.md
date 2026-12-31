# Hidden & Dangerous (1999)

## Release and setup

GOG's release, version 1.3. `files.json` has the XXH3-128 of the program,
its libraries and its data files. `--arg game=DIR` is a folder with the
installed game in `HD`; it is C: in the machine, under an overlay.

The game refuses to start without the keys its setup leaves in the
registry. `voodoo3.conf` writes the three it reads (`Install dir`,
`Install target dir` and `Install type`) and imports them before the game
starts.

## Scene: first-mission

    python fixtures/run.py \
        fixtures/hidden-and-dangerous/first-mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `H&D.EXE` twice from power-on. The first start shows
  the game's setup dialog, which Enter accepts with the Direct3D device it
  found. The second plays the opening films, which the plan skips, takes
  the player name `probe`, and starts the first campaign: its opening
  scene, the briefing and mission 1.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE at 640x480 and a
  Voodoo3 drawn in software (checked at every stop), with no game fixes,
  300000 cycles, from 1999-09-01 12:00:00.
- **What it reaches:** the opening scene of the campaign from 58 s to
  86 s, a dirt road through a wood to a crashed plane, with mountains and
  a cloudy sky behind it; the briefing from 143 s to 167 s; and mission 1
  at its start from 221 s to 236 s.
- **What it is for:** for each large object the game sets Direct3D's clip
  status, processes the corners of the object's box with `ProcessVertices`
  and reads the clip status again, and it leaves the object out if all
  corners are past one side of the view. A wrong clip status shows as a
  missing sky, ground or mountains (#2905).
- **Limits:** the input is at fixed times, with no waits. The player gives
  no orders in the mission.

