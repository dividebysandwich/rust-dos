# Game, Net & Match! (1998)

## Release and setup

Blue Byte's European CD, version 1.02d. It is installed with the disc's own
setup on the built-in Windows 98 SE, in the default folder,
`C:\Bluebyte\GAME, NET & MATCH!`, with the 3dfx renderer (`3dfx=1` in
`GNM.Ini`). `game-net-and-match-demo` has the demo.

- `--arg game=DIR` is the C: drive with that install. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the CD's image, which is D:.

## Scene: glide-menu

    python fixtures/run.py fixtures/game-net-and-match/glide-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `GNM.EXE` from `[autoexec]`, on an 800x600 desktop. The
  plan leaves the film with Esc, moves the pointer into the lower right
  corner of the main menu and then onto Exit, clicks it, and clicks once
  more to leave the credits.
- **What it shows:** the menu's pointer, a racket, goes out of the picture
  at the lower right corner. A build whose screen stays 800x600 while Glide
  shows 640x480 stops it at the left edge of the Start button. The last
  picture is the prompt after the game's end.
- **What it reaches:** `grSstWinOpen` without a window at 640x480, and
  `grGlideShutdown` while the window is shown, both on a desktop of another
  size (`src/win32/glide/window.rs`).
- **Setup:** `voodoo3.conf`, a Voodoo3 that draws in software. 150000
  cycles, from 1998-11-01 12:00:00.

### Results

