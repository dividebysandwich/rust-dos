# Cyberswine

## Release and setup

The 1997 release, a Multipath Movie on one CD. The disc's volume name is
"Cyberswine". Its version is unknown, and no patch was installed.

- `--arg installed=DIR` is the game as its setup, `D:\SETUP.EXE` on the
  CD, left it: `BDE`, `Program Files`, `WINDOWS` and `REGISTRY.REG`. The
  player is `BDE\PROJECTOR.EXE`. The setup ran under the built-in
  Windows 98 SE, and started `DXSETUP.EXE`. The options chosen weren't
  all recorded. A run works on a copy of this folder as C:.
- `--arg disc=FILE` is the disc's CUE sheet, which names
  `Cyberswine.bin`. It is D:, read-only, as a CD-ROM.

`files.json` gives six files in `BDE` (the player, three DLLs and two
`Resource` files), the CUE sheet and the `.bin`. `REGISTRY.REG` isn't in
it. Another install's registry can differ, and that can change the
results.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
drawn in software (checked at every stop) and `pentium_ii`. 100000
cycles, from 1999-06-01 12:00:00.

## What the scene reaches

The player keeps values such as its `Scene` in the registry. In one
traced scene change, which isn't part of this scene, 415 sets were each
followed by a `RegCloseKey`, and 6 values in `REGISTRY.REG` differed
afterwards (#2533). The trace doesn't show the sets' data. The counts
below are for this scene. A build that takes each set as a change writes
all of `C:\REGISTRY.REG` at the close after it.

`count-writes.patch` counts those writes. It applies to 54be48dc (main)
and 4da5db48 (#2535), and is for this check only. It prints one line to
stderr for each whole file that `write_whole_file` writes to a folder
on the host. The line has the file's DOS path and its size. The runner
keeps stderr in the run's `output.txt`, where the `REGISTRY.REG` lines
are counted:

    grep -a "^PROBE wrote" output.txt | grep -c "REGISTRY.REG"

Both programs were built with
`cargo build --release --bin rust-dos -v -j 4`, with the patch applied
to the commit:

| Build | XXH3-128 of `rust-dos.exe` | `REGISTRY.REG` writes |
|---|---|---|
| 54be48dc | `c4f55201a3015134a796e6bf9e63778d` | 2097 |
| 4da5db48 | `8e5a29db6f11039e239e7997a5058f00` | 231 |

Each count is from one run of 75 emulated seconds. No other file was
written that way. `compare.py` says that the two runs are identical. The
count doesn't show how much host time a write takes.

## Scene: intro

    python fixtures/run.py fixtures/cyberswine/intro.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `C:\BDE\PROJECTOR.EXE`, from `[autoexec]`. The
  pointer moves to the player's PLAY button at 5 s. A click at 6 s opens
  the Cyberswine page, and one at 15 s plays the movie. End, which skips
  to the next scene, is pressed at 25, 35, 45 and 55 s.
- **What it shows:** the player's page, then the film from its start and
  after each skip. The screen is black at 25 s. The last two stops, at
  65 and 75 s, have no input.
- **Audio peaks:** each covers the time since the stop before, and the
  first one since the startup pause. There is sound in each stretch from
  15 s on, and none before. Equal peaks don't show that the sound is the
  same.
- **Limits:** the clicks and the End presses come at fixed places and
  emulated times, so look at the pictures. The scene plays only the
  start of the movie, with none of its choices. A run writes about 18 MB
  in its output folder.

### Results

Builds: main at 42aaf952, and 4da5db48, with the runner at 96d2f7d3. The
branch is based on 54be48dc, which differs from 42aaf952 only in
documentation, `AGENTS.md` and a skill. Two runs of 42aaf952 and one of
4da5db48 gave the same results, so there is one table.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 326803617 | `8e845a5737f02c4d2ecf73e093d34c3e` | `36cfa40c52af315411835752336b2246` | 0 |
| 6000 | 6000000000 | 409781266 | `12b149a17bfe51efa228823857dd9f44` | `2c5c64968e55e121b1f522e396b64829` | 0 |
| 15000 | 15000000010 | 1149535035 | `b851849e110295dbb59b13e173105428` | `65a7a67cb6d362b878fece169b6cc444` | 0 |
| 25000 | 25000000000 | 2122696307 | `b51a10493295171c22c46cedc2200d9a` | `d9d57ef9af82289d91e2d90d2c1bbe83` | 28928 |
| 35000 | 35000000000 | 3120415503 | `7ba6412a7f49bf74ec01430a088ee3ec` | `26c5096e27845aea8c6dfefc9736d92e` | 28928 |
| 45000 | 45000000000 | 4101183360 | `4f2483b6d2a5ee05769bc7080292d436` | `8719a6b2dcaee2c8b4337a2db913f6f6` | 28672 |
| 55000 | 55000000000 | 5095568153 | `cbe2fda6055c2ac874d8d18a5ad42787` | `8dfa86c82936f7b3675bbaddabbe6705` | 28928 |
| 65000 | 65000000000 | 6084506197 | `372b80665b2ab51f1b439afd81948421` | `3fab2810098edcb799121b5838db1ffa` | 30208 |
| 75000 | 75000000000 | 7073789548 | `172371fdf772f2e3394cb71bb22d2382` | `5d4c9d7960ff595f2826fbeaf8e0ea5d` | 31232 |
