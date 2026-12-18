# 1st Person Pinball

## Release and setup

Tynesoft's 1989 game, as unpacked: `GAME.EXE` and its data files. The
release's version is unknown. `files.json` has the XXH3-128 of each
file.

- `--arg game=DIR` is the folder with the release's files, which is C:.
  Nothing is installed.

## Scene: name-entry

    python fixtures/run.py \
        fixtures/1st-person-pinball/name-entry.plan.json \
        --setup ega --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `GAME.EXE` from `[autoexec]`. Space ends the title,
  the options show at 24 s (`options`), and the plan answers them. The
  player's name is asked for at 38 s (`name-empty`), and the plan types
  ABC, which shows at 44 s (`name-typed`).
- **Setup:** `ega.conf`. C: has an overlay. 300 cycles: while a key is
  down, the game adds its letter on every pass of a loop, so a faster
  machine fills the field with one key press (10000 cycles) or repeats
  each letter (1000 and 3000 cycles).
- **What it reaches:** the Map Mask that INT 10h's character output
  leaves in mode 0Dh. The game prints the options with it, then draws
  the band with the name's label and box through a copy of its own that
  doesn't set the mask (#3517).

## Results

The pictures' XXH3-128 by build: main at 09381f1a7 and #3517's branch at
33374c4a6. main leaves out the name's label and box, and the
branch draws them.

| Stop | Instructions, main | Instructions, branch | Picture, main | Picture, branch |
|---|---|---|---|---|
| `options` | 6857622 | 6857622 | `9a2e9ae3de7ece94020bdb69e07b054a` | the same |
| `name-empty` | 11054951 | 11054951 | `182cabde3acb0aaadf0dd0b2678f706b` | `c62daef0f9cf9afae68a4e81e786f596` |
| `name-typed` | 12854951 | 12854951 | `2b854ddbdc906cfb6848afb02a784ac3` | `830924074565b4171bcf17d585628047` |
