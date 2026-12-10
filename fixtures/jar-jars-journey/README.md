# Star Wars: Jar Jar's Journey Adventure Book

## Release and setup

The Lucas Learning CD of 1999, as an .iso. Its `SETUP.EXE` installs the
game, and `DEMO-Y~1.EXE` installs a demo of Yoda's Challenge; both are
InstallShield setups for Windows 95, run here on the built-in Windows
from the disc.

- `--arg disc=FILE` is the .iso, which is D:. `files.json` has its
  XXH3-128.
- `--arg c=DIR` is an empty folder, which is C: with an overlay.
  `files.json` lists its `AUTOEXEC.BAT` and `CONFIG.SYS` as absent.

Both scenes: `win.conf` (`cd_speed` at its default, `max`), 50000
cycles, from 1999-09-01 12:00:00. The plan types the setup's path at
4 s, with shots at 10, 15, 20, 25 and 30 s.

## Scene: setup

    python fixtures/run.py fixtures/jar-jars-journey/setup.plan.json \
        --setup win --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg disc=FILE

- **What it reaches:** Win32 `ReadFile` from the disc, 17 calls to 30 s
  (`[W32]` `KERNEL32.ReadFile` in the log). The license agreement shows
  at 30 s.
- **Results**, main at 83c8abc2c against #3725 at the commit that added
  this plan: all 6 stops identical, and 17 calls on both. The picture
  at 25 and 30 s is `fe60dc5189c455d2a0f7383ac2782290`.

## Scene: yoda-demo-setup

    python fixtures/run.py fixtures/jar-jars-journey/yoda-demo-setup.plan.json \
        --setup win --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg disc=FILE

- **What it reaches:** Win32 `ReadFile` from the disc, 10 calls to
  30 s. The setup's Welcome page shows at 30 s.
- **Results**, main at 83c8abc2c against #3725 at the commit that added
  this plan: all 6 stops identical, and 10 calls on both. The picture
  at 25 and 30 s is `b0fe3b54f40c89ce4f02c15e5866983d`.
