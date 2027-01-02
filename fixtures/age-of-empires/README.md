# Age of Empires Gold Edition (1999)

## Release and setup

Age of Empires and The Rise of Rome from the Gold Edition's CD, installed
with its own setup on the built-in Windows 98 SE. The version is unknown:
it isn't checked beyond the hashes in `files.json`, which has the game's
program and `language.dll`, the install's `REGISTRY.REG` and `system.ini`,
the Indeo 4 codec the setup installed, and the disc. rust-dos plays the
films with its own codec.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Microsoft Games\Age of Empires`, `WINDOWS` and `REGISTRY.REG`. It
  is C: in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

## Scene: intro

    python fixtures/run.py fixtures/age-of-empires/intro.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE
    python fixtures/age-of-empires/jumps.py WORK/NAME

- **What it runs:** `EMPIRES.EXE` from power-on, with no input. The two
  logo films play, then the intro film. A picture every 100 ms from 34 to
  42 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3
  (checked at every stop), `pentium_ii`, 128 MB. 150000 cycles, from
  1999-06-01 12:00:00.
- **What it reaches:** the start of `INTRO.AVI`, an Indeo 4 film of 320 by
  240 at 15 frames a second with bidirectional frames (#5749): its fade in
  and a slow flight over a field. `jumps.py` lists the pictures that are
  closer to one of 0.2 to 2.5 s before than to the one right before them.
- **Limits:** the stops are at fixed times, with no waits.

### Results

| Build | `jumps.py` |
|---|---|
| main at 5422d0396 | 21 of 81 pictures jump back, one each second by 0.7 s |
| cee97c3ac, with #5749's fix | 0 of 81 pictures jump back |

One run of each, from power-on.
