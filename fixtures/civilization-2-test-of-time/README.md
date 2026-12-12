# Civilization II: Test of Time

## Release and setup

The disc is the Hasbro Interactive CD of 1999 (a `.cue` and one `.bin`).
The game was installed from it on rust-dos's built-in Windows 98 SE:
Typical setup, the default folder, DirectX Media 6 from the disc, no
DirectX 6 drivers, no registration. No patch is applied. Nothing else was
checked to tell which release it is.

- `--arg game=DIR` is the installed C: drive, with an overlay. Its
  `civ2.exe` and `Intro.dll` are in `files.json`.
- `--arg disc=FILE` is the `.cue`, as D:. It and its `.bin` are in
  `files.json`.

`s3.conf`: the built-in Windows 98 SE, `svga_s3`, `pentium_ii`, 128 MB.
150000 cycles, from 1999-11-01 12:00:00. `[autoexec]` starts `CIV2.EXE`
from its folder.

## Scene: intro

    python fixtures/run.py \
        fixtures/civilization-2-test-of-time/intro.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

No input. Shots every 4 s from 10 s to 90 s cover the MicroProse logo and
the intro film. Both are Indeo 5 films that the game plays into an 8-bit
DIB, after ICM_DECOMPRESS_GET_PALETTE and ICM_DECOMPRESS_SET_PALETTE
(#3942). On builds without #3948, those calls fail and the films show in
posterized, wrong colours. With it, they show in their own colours.
