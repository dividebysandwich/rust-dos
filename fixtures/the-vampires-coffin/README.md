# The Awesome Adventures of Victor Vector & Yondo: The Vampire's Coffin

## Release and setup

The Sanctuary Woods CD of 1993, for the Mac and the PC, as an .iso.
No patch is known. The PC side is a Windows 3.1 Director projector,
`VAMPIRE\VAMPIRE.EXE`, which runs from the disc on the built-in
Windows. Its setup only makes a Program Manager item, so the scene
starts the projector from the disc directly.

- `--arg disc=FILE` is the .iso, which is D:. `files.json` has its
  XXH3-128.
- `--arg c=DIR` is an empty folder, which is C: with an overlay.
  `files.json` lists its `AUTOEXEC.BAT` and `CONFIG.SYS` as absent.

## Scene: opening

    python fixtures/run.py fixtures/the-vampires-coffin/opening.plan.json \
        --setup max --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg disc=FILE

- **What it runs:** the plan types `D:\VAMPIRE\VAMPIRE.EXE` at 5 s and
  takes a shot every 50 ms from 5.05 to 17 s: the projector's start, the
  Sanctuary Woods logo, the opening's pictures and the hexagon that
  ends it.
- **Setups:** `max` is `cd_speed=max`, the default, where a CD read
  takes 1 ms at most, and took none in the results below. `2x` is
  `cd_speed=2x` (#3725). Both set `windows_color_depth=8`, the game's
  256 colours. 50000 cycles, from 1993-11-08 12:00:00.
- **What it reaches:** with `2x`, the reads of the projector, its DLLs
  (`[W16] Loaded` lines from D:) and its movies take the drive's time.
- **Results**, main at 83c8abc2c against #3725 at the commit that added
  this plan:
  - `max`: all 241 stops identical to main. The logo comes at 6.15 s
    and the hexagon at 7.00 s, 0.85 s later.
  - `2x`: the logo comes at 12.40 s, 7.40 s after the prompt, and the
    hexagon at 15.05 s, 2.65 s later.
