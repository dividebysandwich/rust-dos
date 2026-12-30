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

Expected on Windows without a window, as the commit "Evidence pass: the
protected-mode routines reach every mode's banks" gave it:

| Setup | Stop (ms) | Decoded RGBA XXH3-128 | Guest instructions |
|---|---|---|---|
| `vesa-1600x900` | 10000 | `c63c3a3b5123377059cefc8fbe2386eb` | 1,777,174,649 |
| `vesa-1600x900` | 15000 | `fa75a6660fd370b005d1edc855a38322` | 2,676,288,502 |
| `vesa-1600x900` | 20000 | `fa75a6660fd370b005d1edc855a38322` | 3,580,944,925 |
| `vesa-1600x900` | 30000 | `fa75a6660fd370b005d1edc855a38322` | 5,390,343,825 |
| `vesa-1600x1200` | 10000 | `48956755045fe10a0816a685269705c9` | 1,774,393,777 |
| `vesa-1600x1200` | 15000 | `c9f5ad14f6bb5bf40db848d5001cbd65` | 2,672,694,915 |
| `vesa-1600x1200` | 20000 | `c9f5ad14f6bb5bf40db848d5001cbd65` | 3,573,977,823 |
| `vesa-1600x1200` | 30000 | `c9f5ad14f6bb5bf40db848d5001cbd65` | 5,376,286,843 |
