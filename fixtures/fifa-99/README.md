# FIFA 99

The USA edition, Rev 1, with the 1.11 patch from its own disc installed.

## Setup

- `disc` is the CUE sheet of the disc, with its raw BIN beside it.
- `installed` is C: from the built-in Windows 98 SE. Start with an empty
  writable folder and a `svga_voodoo3`, run `AUTORUN.EXE` of the disc and
  take English and the typical installation, with Register Later. Then run
  `FIFA99~1.EXE` in the disc's `PATCH` folder, and `3dsetup.exe` in the
  game's `setup` folder: take 3dfx Voodoo3 and 1024x768. As installed, the
  game draws in software. The plan uses an overlay on this folder.

## A match

    python fixtures/run.py fixtures/fifa-99/match.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

The plan skips the opening film, starts a friendly match and plays its
first minutes. The menus are 640x480 and the match is 1024x768, both
through Glide. At the plan's speed the film leaves out every second line,
as the game does on a slow processor. The black edges around the nearest
spectators are the game's: it draws them opaque, with an alpha test that
passes the filtered edge.
