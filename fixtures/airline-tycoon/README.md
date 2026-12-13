# Airline Tycoon

## Release and setup

The scene starts the German CD release of Airline Tycoon (1998),
installed with the disc's own `SETUP.EXE` under the built-in Windows
98 SE. The disc stays in drive D: while the game runs.

- `--arg game=DIR` is the installed C: drive, with the game in
  `Program Files\Airline Tycoon`. It is C: in the machine, with an
  overlay, so a run changes nothing in it.
- `--arg disc=FILE` is the disc's cue sheet, in drive D:.

`files.json` checks the program the scene starts and the disc image.

The scene uses `s3.conf`: the built-in Windows 98 SE, the S3 card,
`pentium_ii`, 128 MB. 150000 cycles, from 1998-11-01 12:00:00.

## Scene: intro

    python fixtures/run.py fixtures/airline-tycoon/intro.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `AT.EXE`, from `[autoexec]`, with no input.
- **What it shows:** the opening film from 5 s to 60 s, a flight over
  hills and a lake that ends with a plane on a runway.
- **What it reaches:** the game's paint handler. It draws its status
  bar while `timeGetTime` minus a time that starts at 0 is between
  600 ms and 5 s, and the game sends its first `WM_PAINT` before it has
  loaded the bitmaps the bar uses. On Windows the clock counts from the
  system's start, so it reads over 5 s at that point and the handler
  skips the bar. A clock that starts near 0 at the game's start makes
  the handler draw the bar, which reads a null pointer and stops the
  game (#3989).

## Results

| Build | What the scene showed |
|---|---|
| main at d9a4b5337 | The DOS prompt from 5 s on: `AT.EXE` ended at its first paint. |
| #4003 at 6640bc7f5 | The opening film at every stop, 5 s to 60 s, with `AT.EXE` running in 640x480. |
