# Duke Nukem 3D shareware 1.3D (1996), for DOS

`DUKE3D.EXE` of the shareware, installed in `\DUKE3D`. `files.json` has the
XXH3-128 of the program and its data.

- `--arg game=DIR` is the folder that holds `DUKE3D`, mounted as C: with
  an overlay.

## Scene: first-level

    python fixtures/run.py fixtures/duke-nukem-3d/first-level.plan.json \
        --setup vesa-1600x900 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `[autoexec]` puts the size into the overlay's
  `DUKE3D.CFG` (`ScreenMode = 1`, `ScreenWidth`, `ScreenHeight`) and starts
  the first level with `DUKE3D.EXE /v1 /l1`. The plan has no input. Stops
  at 10, 15, 20 and 30 s.
- **Setups:** `vesa-1600x900`, a size that no real card's list has, from
  `extra_vesa_modes=1600x900x8`, and `vesa-1600x1200`, VESA mode 11Ch,
  which `machine=svga` has without a setting. Both are a Pentium with
  32 MB, at 200000 cycles from 1999-06-01 12:00:00.
- **What it reaches:** an added mode of 8 bits, found through the mode
  list and drawn through its frame buffer.
- **Limits:** the game's own engine ends at 1600 columns. At 1640x900 and
  1920x1080 the mode is set, but the columns from 1600 on hold stray or
  stale pixels, and at 1920x1080 the level stands still. 1600x1080 plays
  as it should, so it is the width that is too much for the game.
