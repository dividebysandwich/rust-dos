# Crime Patrol (ReelMagic)

## Release and setup

The 1994 release for the ReelMagic card, on one disc, installed.
`files.json` has the hashes of the disc and of the installed files.

- `--arg folder=DIR` is a folder with the installed game in `CPMPEG`, which
  is C: and has an overlay.
- `--arg disc=IMAGE` is the disc's image, which is D:, a CD-ROM drive.
- `s3.conf` has the card (`reelmagic=true`), and starts the game's own
  batch file.

## Scene: gang-fight

    python fixtures/run.py \
        fixtures/crime-patrol-reelmagic/gang-fight.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg folder=DIR --arg disc=IMAGE

- **What it runs:** the attract film (`attract-10`, `attract-30`), the menu
  (`menu-32`), a new game with its choice of places (`rookie-36`), and the
  gang fight, where the plan shoots five men as they show. After each of
  `hit-1` to `hit-5` the score is 10 more, up to 50, and all three badges
  are left.
- **What it reaches:** scenes that lie one after another in one file of
  364 MB, each with its end code; the film's position in bytes, by which
  the game decides what a shot hits; and a loop of DOS calls with
  interrupts off in the menu (#5648).
- **Setup:** `s3.conf`, 20000 cycles.
