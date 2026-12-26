# Sid Meier's Colonization (1994)

The Windows version, a Win16 program that draws with WinG, from the
rereleased CD. Its disc also has the DOS version, which no scene runs.

## Setup

- `--arg disc=FILE` is the disc's CUE sheet, with its 27 tracks beside
  it. `files.json` has their hashes.
- `--arg game=DIR`, for `new-world`, is the C: drive that the disc's own
  installer (`INSTALL\SETUP.EXE`) leaves with the folder it offers,
  `C:\MPS\COLWIN`.
- `--arg empty=DIR`, for `install`, is an empty folder.

The folders are mounted with an overlay, so a run changes nothing in
them. Both scenes run on the built-in Windows 98 SE, on a 640x480
desktop of 256 colours, on an S3 Trio64 with 64 MB. 20000 cycles, from
1996-12-26 12:00:00.

## Scene: install

    python fixtures/run.py fixtures/colonization/install.plan.json \
        --setup install --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the installer, with the folder and the program group
  it offers, and then WinG's setup, which it starts.
- **What it shows:** the installer's folder at 8 s, its group at 34 s,
  the notes at 42 s, "Setup Succeeded!" of WinG's setup at 50 s, and the
  DOS prompt at 56 s.
- **What it reaches:** four Win16 tasks. The installer's two and WinG's
  setup's two run at the same time, and three of them end while others
  still run.

## Scene: new-world

    python fixtures/run.py fixtures/colonization/new-world.plan.json \
        --setup play --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `COLONIZE.EXE`. It starts a game in the New World as
  England on the easiest level, skips the voyage, closes the captain's
  advice and sails three squares west.
- **What it shows:** the intro at 12 s, the title at 16 s, the menu at
  20 s, the choices up to the audience with the king at 40 s, the
  captain at 60 s, and the map with the ship from 62 s.
- **What it reaches:** WinGCreateBitmap and DeleteObject of its bitmaps
  for each part of the map that is drawn again.
