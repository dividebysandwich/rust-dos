# Ascendancy (CD)

## Release and setup

Version 1.6, from the USA CD of 1995, and the publisher's patch to
1.6.5, which is a new `ASCEND.EXE` named `PATCH.EXE`.

- `--arg empty=DIR` is an empty folder, the drive C: that the setup
  installs to, through an overlay.
- `--arg disc=FILE` is the disc's CUE sheet, which names
  `Ascendancy (USA).bin`. It is D:, read-only, as a CD-ROM.
- `--arg patches=DIR` is E:, read-only. It holds `PATCH.EXE` and an
  `APPLY.BAT` with one line, ended by CR LF:

      COPY E:\PATCH.EXE C:\ASCEND\ASCEND.EXE

## Scene: launch

    python fixtures/run.py fixtures/ascendancy/launch.plan.json \
        --setup launch --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE --arg patches=DIR

- **What it runs:** the `[launch]` section of `launch.conf`: the CD's
  `INSTALL.BAT`, the `patch=` line and the game, with `v` for its
  argument, which makes it print its version and end. The plan accepts
  the setup's folder and picks no sound card.
- **What it shows:** the last picture has `Ascendancy version 1.6.5`.
  Without the patch it is 1.6, as from a build that doesn't know
  `patch=`, which runs with
  `--allow-warning "unknown setting 'patch'"`.
- **What it reaches:** `PATCHONCE` (`src/patch_once.rs`) after a DOS
  installer, with a batch file for the patch.
