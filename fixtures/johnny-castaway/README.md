# Johnny Castaway (Screen Antics)

## Release and setup

Sierra's Screen Antics: Johnny Castaway, a Windows 3.1 screen saver
from 1992, on its install disk. The version is unknown. `files.json` has
the XXH3-128 of the disk's files.

- `--arg install=DIR` is a folder with the install disk's files, D:.
  Its `SETUP.EXE` is InstallShield's Windows 3.1 setup launcher (an NE
  program), whose DOS stub prints "This program requires Microsoft
  Windows."
- `--arg c=DIR` is an empty folder, C:, which the run writes to through
  an overlay.

## Scene: setup

    python fixtures/run.py fixtures/johnny-castaway/setup.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg install=DIR

- **What it runs:** `SETUP` typed at D:'s prompt from `[autoexec]`, as a
  player starts a Windows setup from its disk. `svga.conf` has no
  `builtin_windows` line, so each build runs it with its own default: the
  built-in Windows on demand (`builtin_windows=auto`) since #3781, the DOS
  stub before.
- **Stops:** 3, 10, 20 and 40 s, a picture each, with `program`,
  `cpu_mode` and `last_exit` from `/api/status`. No input.
- **Results:** with `builtin_windows=false` (main b1e3aeac3, before #3781)
  the stub's "This program requires Microsoft Windows." is on the screen
  from 3 s, and the prompt is back. With `builtin_windows=auto` (#3781 at
  a5fc54beb) the built-in Windows starts InstallShield's setup, and at 40 s
  its "Installing Screen Antics" screen asks where to install, offering
  `C:\SIERRA\SCRANTIC`.
