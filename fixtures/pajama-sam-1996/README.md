# Pajama Sam: No Need to Hide When It's Dark Outside (1996 CD)

## Release and setup

The English CD of 1996 (Humongous Entertainment), played from the CD: its
own setup says that Windows 95 needs no install, and its readme does too.
No later patch is known.

- `--arg cd=FILE` is the CD as an ISO. `files.json` checks its XXH3-128.
- `--arg c=fixtures/pajama-sam-1996/c` is drive C, which the runner copies.
  It holds `WINDOWS\HEGAMES.INI`, written by us: the game's own test keys
  (`WhosABigCheater=i`), so that G opens its room picker, and where the
  game is.

`win98se.conf` is the built-in Windows as 98 SE at 640x480, with an S3
card in software, a Pentium III and 64 MB.

## Scene: branch

    python fixtures/run.py fixtures/pajama-sam-1996/branch.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --no-state-cache --arg cd=ISO \
        --arg c=fixtures/pajama-sam-1996/c

- **What it shows:** the game fix `pajama-sam-branch-sock` (#5151). The
  start time makes the new game draw no sock for the forest path. The plan
  skips the opening (`bedroom`), opens the room picker (`picker`) and the
  forest path (`path`), clicks the empty branch at the top right
  (`branch`), and then clicks where the laundry basket is (`basket`).
- **With the fix,** the click walks Sam on to the talking trees. Without
  it, the laundry room opens with no sock in the hand, and the next click
  gives the "Internal Error" box, as on Windows 98 SE. The log's
  `[game fix] pajama-sam-branch-sock` line says that the fix applied.
- **Other draws:** where a new game puts its socks depends on the time and
  the speed. At `05:35:15` a white sock lies at the foot of the tree, and
  without the fix the empty branch hands out that one. At `05:36:20` the
  green sock hangs on the branch, and is picked up with the fix too.
- **Limits:** the clicks go in at fixed times, since the pictures move all
  the time. The rest of the game isn't reached.

### Results

From power-on, without the state cache, on Windows (2026-12-23): main's
a898858ae, before the fix, and a1a5c2a3f, with it. Pictures are MD5.

| Stop | Without the fix | With the fix |
|---|---|---|
| 43000 ms (`bedroom.png`) | `65d6d9e25017a7537cdbe3e09b624630` | the same |
| 47000 ms (`picker.png`) | `162825216d5964b8db10d41edce8fd92` | the same |
| 57000 ms (`path.png`) | `69a9ebe4afa99766afc895d1301b8699` | the same |
| 66000 ms (`branch.png`) | `7297e0cdaed094552ae79cecac3ec062` | `27ae0913ff681d8ce442fe4b4e4a0637` |
| 72000 ms (`basket.png`) | `8a9117d0a3486369d848c2f15bf0eebd` | `1c16fde330a3f1a9fc04aefa64ba458b` |
