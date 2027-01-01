# Return to Zork (ReelMagic)

## Release and setup

The 1994 release for the ReelMagic card, on one disc, installed.
`files.json` has the disc's hash and what the folder holds.

- `--arg folder=DIR` is a folder with the installed game in `RTZ-RM`,
  which is C: and has an overlay.
- `--arg disc=IMAGE` is the disc's image, which is D:, a CD-ROM drive.
- `s3.conf` has the card (`reelmagic=true`), and starts the game's own
  batch file.

## Scene: start

    python fixtures/run.py \
        fixtures/return-to-zork-reelmagic/start.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg folder=DIR --arg disc=IMAGE

- **What it runs:** the game's start, without a key pressed: the logo and
  the films of the introduction (`logo-08` to `flight-96`), the credits
  over them (`credits-124`), and the first screen with the vulture and
  the wizard (`vulture-176`, `wizard-184`). At `pass-200` the player can
  move.
- **What it reaches:** the card's driver loaded high by the game's loader,
  and films whose bytes the game's own routine brings, through DOS and out
  of extended memory (the still behind `pass-200`). The game's graphics
  lie over the films by palette index. The films are altered ones. One
  frame in 16 of the introduction's sound is a byte shorter than its
  header says. Where the frames after those are lost, the sound falls
  behind and stops at 30 s, and the peak at `flight-96`, of the sound
  since the stop before it, is 0.
- **Setup:** `s3.conf`, 20000 cycles.
