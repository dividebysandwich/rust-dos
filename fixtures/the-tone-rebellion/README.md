# The Tone Rebellion

## Release and setup

The scenes run the game patched to 1.31E: the disc's setup
(InstallShield, default folder `C:\Program Files\Tone`) run on
rust-dos's built-in Windows 98 SE, then `Float.exe` from the
publisher's 1.31 English patch copied over the installed `FLOAT.EXE`.
The disc's own game is 1.16E. The XXH3-128 of `FLOAT.EXE`, and of
the disc image's sheet and track, are in `files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\TONE` in it and the registry the setup
  wrote.
- `--arg disc=FILE` is the game's disc image, a CUE sheet with its
  track beside it, which is D:. The game reads its music and intro
  from the disc.


## Scene: menu

    python fixtures/run.py fixtures/the-tone-rebellion/menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FLOAT.EXE` from power-on with no input. The
  stops with pictures are at 5, 10, 20, 30, 40, 50 and 60 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3` drawn in software (`video.voodoo.opengl` is false at
  every stop), `pentium_ii`, 64 MB, and the install as C: with an
  overlay. 100000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the main menu from 5 s, in 640x480 with 8
  bits, with the title and then the credits moving over it. The game
  draws with DirectDraw alone into one plain system-memory surface
  (`DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY`, 640x480, 8 bits,
  in `/api/win32/ddraw`) and blits it to the primary: it doesn't
  flip (`activity.flips` is 0).
- **Limits:** one surface that stays for the whole scene, so the
  scene doesn't reach creating and releasing surfaces, many surfaces
  or large ones.

## Scene: islands

    python fixtures/run.py fixtures/the-tone-rebellion/islands.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `FLOAT.EXE` from power-on. A click at 8 s picks
  "New Game", one at 13 s picks a tribe (the sign on the right), one
  at 17 s the arrow at the bottom right. Two more clicks at the same
  place at 22 and 27 s were recorded with it. The stops with pictures
  are from 5 to 60 s.
- **Setup:** as `menu`.
- **What it reaches:** the menu at 5 and 8 s, the choice of a tribe at
  12 and 16 s, and from 20 s a view of islands that move from stop to
  stop. The same one plain system-memory surface at every stop.
- **Limits:** as `menu`. Whether the view from 20 s is the game in
  play or a screen that waits for a choice wasn't confirmed: nothing
  is picked there.
