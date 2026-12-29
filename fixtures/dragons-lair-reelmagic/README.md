# Dragon's Lair (ReelMagic)

## Release and setup

The 1994 release for the ReelMagic card, on one disc. `files.json` has the
disc's hash and what the folder holds.

- `--arg folder=DIR` is a folder with
  `DRAGON.EXE` from the disc, which is C: and has an overlay.
- `--arg disc=IMAGE` is the disc's image, which is D:, a CD-ROM drive.
- `s3.conf` has the card (`reelmagic=true`), and starts rust-dos's own
  `FMPDRV` before the game, as the disc's batch file starts the card's.

## Scene: start

    python fixtures/run.py \
        fixtures/dragons-lair-reelmagic/start.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg folder=DIR --arg disc=IMAGE

- **What it runs:** the game asks how it is played (`question`), and the
  plan answers with the keyboard. The attract film plays (`film-08`,
  `film-14`, `film-20`). Space then starts a game, whose scenes play
  from the same film (`game-24` to `game-42`). The plan presses nothing
  there, so the player loses.
- **What it reaches:** the card's driver (INT 80h and up): opening a film
  by its name, playing, seeking to a scene and pausing, and the film's
  picture and sound. Without the card the game doesn't start.
- **Setup:** `s3.conf`, 20000 cycles.
