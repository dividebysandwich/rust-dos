# JumpStart Around the World - 1st Grade

## Release and setup

The bonus CD of JumpStart 1st Grade Deluxe (Knowledge Adventure, 2000;
the disc's volume is dated 2000-06-05). It holds "JumpStart Around the
World - 1st Grade", a Macromedia Director projector (`ATW.exe`, started
by the launcher `jsatw.exe`) whose movies and casts have long names,
such as `atw_start.dcr`. `files.json` has the XXH3-128 of the disc image
and of the launcher, the projector and its first movie.

- `--arg game=DIR` is C:: a new install by the CD's `JSATW\SETUP.EXE`
  (Express install, with the QuickTime 4 it offers) on the built-in
  Windows (98 SE). The game goes to
  `C:\Program Files\Knowledge Adventure\JSATW`.
- `--arg disc=FILE` is the CD's ISO image, which is D:.

## Scene: start

    python fixtures/run.py \
        fixtures/jumpstart-around-the-world/start.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts `jsatw.exe`, which starts
  `ATW.exe`. The plan sends no input.
- **Setup:** `win98se` is the built-in Windows 98 SE on the default
  card, `svga` (checked at every stop), a Pentium II with 128 MB, no
  window, C: with an overlay, 30000 cycles from 2000-07-01 12:00:00.
- **What it reaches:** pictures at 20, 40, 60 and 90 s: the
  projector's intro film, then the grade picker by 90 s. Before #3656
  was fixed, the projector couldn't find `atw_start.dcr` through
  MSVCRT's `_access` and showed a "Where is "atw_start"?" dialog at
  every stop from 20 s on. With #3656 fixed and before #3658 was, the
  projector found its movie and quit at its call of GDI32's
  GetFontLanguageInfo, which the built-in Windows didn't have.
