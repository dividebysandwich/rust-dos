# CHIP CD-ROM 2

## Release and setup

The second CHIP CD-ROM, a German magazine's disc of 1995 (volume label
`CHIP2`), as a CUE sheet with one data track. Its front end,
`CHIP.EXE`, is a Windows 3.1 program, and its `SW` folder holds DOS
shareware and demos.

- `--arg disc=FILE` is the CUE sheet, which is D:. `files.json` has the
  XXH3-128 of the sheet and its `.bin`.
- `--arg c=DIR` is an empty folder, which is C: with an overlay.
  `files.json` lists its `AUTOEXEC.BAT` and `CONFIG.SYS` as absent.

Both scenes: 50000 cycles, from 1995-06-01 12:00:00. `win.conf` keeps
`cd_speed` at its default, `max`; `2x.conf` sets `cd_speed=2x` (#3725).

## Scene: front-end

    python fixtures/run.py fixtures/chip-cd-rom-2/front-end.plan.json \
        --setup win --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg disc=FILE

- **What it runs:** the plan types `D:\CHIP.EXE` at 4 s, on the
  built-in Windows. Shots at 10, 15, 20, 25 and 30 s; the front end's
  "Plug & Play" welcome page shows from 15 s.
- **What it reaches:** a Win16 program that loads its own DLL from the
  disc through the DLL search: the log has
  `[W16] Loaded AAPLAY (D:\SYSTEM\AAPLAY.DLL)`.
- **Results**, main at 83c8abc2c against #3725 at the commit that added
  this plan: all 6 stops identical with `win`. The picture at 15 to
  30 s is `f82983c65b43592b736d1c1bf137c16c`.

## Scene: out-of-this-world-demo

    python fixtures/run.py fixtures/chip-cd-rom-2/out-of-this-world-demo.plan.json \
        --setup win --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg disc=FILE

- **What it runs:** the DOS demo of Out of This World in
  `SW\OOTWDEMO\FREE`, started from the disc with `OOTWDEMO` (its own
  `RUNME.BAT` runs its sound setup first, and the disc's `CONFIG.DAT`
  already holds one). At 8 s the plan presses Space past its notice,
  and the intro plays with no more input. A shot every second from 9
  to 40 s.
- **What it reaches:** DOS file reads (INT 21h) from a CD: the demo
  loads its `BANK*` files as the intro goes on.
- **Results**, main at 83c8abc2c against #3725 at the commit that added
  this plan:
  - `win`: all 34 stops identical to main.
  - `2x`: every shot differs from `win`'s. The same pictures come
    later, as each load waits for the drive: the one of 11 s at 14 s,
    and the one of 28 s at 31 s.
