# Tomb Raider: The Lost Artifact (CD)

## Release and setup

The USA release of 2000, version 1.00.000, installed from its CD on the
built-in Windows 98 SE with the setup's own choices.

- `--arg installed=DIR` is C: after the setup: `C:\Program Files\Core
  Design\Tomb Raider - The Lost Artifact`, the setup's `REGISTRY.REG` and
  its `WINDOWS` folder. The game must not have been started in it:
  `files.json` checks that there is no `config.txt`, the settings that the
  game's first start writes, and no saved game.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:. The levels
  and films stay on the disc.

## Scene: first-level

    python fixtures/run.py \
        fixtures/tomb-raider-the-lost-artifact/first-level.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the first start with its hardware dialog, whose
  settings (Direct3D, 640x480 with 16 bits, z-buffer) are taken as they
  are, the two films, both cut short with Escape, the title screen, a new
  game with the flight over the castle, a saved game, the climb over the
  vine-covered wall and the inventory. It ends at 128 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_iii`, 128 MB. 300000
  cycles, from 2000-04-01 12:00:00.
- **What it reaches:** the reads and writes of CR4 with which the game's
  protection starts (#5256), Direct3D 5 on the Voodoo3 at 640x480 with a
  z-buffer, the films' decoder and DirectSound.
- **Limits:** the pictures are compared, but no wait checks them.
