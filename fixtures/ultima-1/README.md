# Ultima I - The First Age of Darkness

## Release and setup

Origin's 1986 version for DOS, as unpacked: `ULTIMA.EXE` and its data
files. The release's version is unknown. `files.json` has the XXH3-128
of each file.

- `--arg game=DIR` is the folder with the release's files, which is C:.
  Nothing is installed.

## Scene: new-game

    python fixtures/run.py fixtures/ultima-1/new-game.plan.json \
        --setup ega --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `ULTIMA.EXE` from `[autoexec]`. The plan makes a
  character named abc (`attributes` to `save`), continues the game with
  it (`characters`), walks two steps north (`game`, `game-moved`), shows
  the inventory (`stats`) and goes back to the map (`end`) at 101 s.
- **Setup:** `ega.conf`. C: has an overlay, where the game saves the
  character. 3000 cycles.
- **What it reaches:** INT 10h's teletype output (AH=0Eh) in mode 0Dh, for all
  its text (`video::pixels::draw_char`).

## Results

@R@
