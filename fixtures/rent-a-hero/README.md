# Rent-A-Hero (1998)

## Release and setup

The European release on two CDs, installed to the setup's own folder.
`files.json` has the XXH3-128 of the game's program, of the registry file
and of the first disc.

- `--arg game=DIR` is a folder that was drive C: when the game was
  installed, with `REGISTRY.REG` beside `PROGRAM FILES`. The runner puts an
  overlay on it.
- `--arg disc=FILE` is the first disc's CUE sheet. It is D:, a read-only CD.

`intro.conf`: the built-in Windows 98 SE, an S3 card, `pentium_ii`,
128 MB, 100000 cycles, from 1998-11-01 12:00:00.

## Scene: intro

    python fixtures/run.py fixtures/rent-a-hero/intro.plan.json \
        --setup intro --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the game from its start through the intro that it plays
  by itself, without any input.
- **What it reaches:** Indeo 5 films with transparency, which the game lays
  over other films with a source colour key (#1151). They are the hero on
  the glider, at the stops from 134 s to 218 s. Before the fix each is a
  grey box with green bands at its edges.
- **Limits:** the stops are at fixed times, with no waits, so a build that
  runs the intro faster or slower shows other pictures.
