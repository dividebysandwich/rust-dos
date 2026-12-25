# Pajama Sam: No Need to Hide When It's Dark Outside (1996 CD)

## Release and setup

The English CD of 1996 (Humongous Entertainment), played from the CD: its
own setup says that this version of Windows needs no install. No later
patch is known.

- `--arg cd=FILE` is the CD as an ISO. `files.json` checks its XXH3-128.
- `--arg c=FOLDER` is a copy of this folder's `c`, which the runner copies
  once more for each run. Make the copy outside the checkout, and give the
  same one to runs that are compared: `compare.py` refuses runs whose
  folders or file times differ.

`c/WINDOWS/HEGAMES.INI` is ours. It names the CD as the place of the
game's data, says that the game's setup has run (`SetupHasBeenRun=1`), and
turns on the game's own test keys (`WhosABigCheater=i`), so that G opens
its room picker.

`win98se.conf` is the built-in Windows as 98 SE at 640x480, with an S3
card in software, a Pentium III and 64 MB. Its desktop has 256 colors: at
another depth the game first shows a warning about that. It lists the fix
that the scene takes. `fixoff.conf` is the same with `game_fixes=none`. A
build from before the fix refuses the line of `win98se.conf`, but takes
that of `fixoff.conf`.

## Scene: branch

    python fixtures/run.py fixtures/pajama-sam-1996/branch.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --no-state-cache --arg cd=ISO --arg c=COPY-OF-C

- **What it shows:** the game fix `pajama-sam-branch-sock` (#5151). The
  start time makes the new game draw no sock for the forest path. The plan
  closes the registration picture (`dialog`), ends the opening and Sam's
  words with Escape (`bedroom`), opens the room picker (`picker`) and the
  forest path (`path`), clicks the empty branch at the top right
  (`branch`), and then clicks where the laundry basket is (`basket`).
- **With the fix,** the click walks Sam on to the talking trees. Without
  it, the laundry room opens with no sock in the hand, and the next click
  gives the "Internal Error" box, as on Windows 98 SE. The log's
  `[game fix] pajama-sam-branch-sock` line says that the fix applied.
- **Waits:** for the picture of the dialog, the room picker and the path
  without a sock. The game refuses G while Sam talks, so the plan presses
  it three times before it waits for the picker, which stays when G is
  pressed again. The bedroom and the last two stops have fixed times after
  a wait, since Sam and the trees move there all the time.
- **The draw:** where a new game puts its socks depends on the start time
  and on what the game does until then. If the wait `path` isn't met,
  first look whether a sock lies at the foot of the tree (white) or hangs
  on the branch (green). Then the game drew another one, and the plan
  needs another start time. Without the fix the empty branch hands out the
  white sock too. The green one is there to be picked up.
- **Limits:** the rest of the game isn't reached.

### Results

From power-on, without the state cache, on Windows (2026-12-23), on
a1a5c2a3f, by `compare.py --table`. Setup `win98se`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000011 | 20954 | none | `694c3a10b3d4b0476bce5e67533c843a` | 0 |
| dialog+24000 | 25010000004 | 3254429144 | `1f497e93c65f7a55d6624305a0a325c9` | `694c3a10b3d4b0476bce5e67533c843a` | 32411 |
| picker+500 | 31940000004 | 4336837936 | `c1d0f28e409ed2437364fb7c8d349fbe` | `694c3a10b3d4b0476bce5e67533c843a` | 15018 |
| path+1000 | 33224000004 | 4536415339 | `8c832b5993d23ebcde7ce6c039038986` | `694c3a10b3d4b0476bce5e67533c843a` | 15104 |
| path+10000 | 42224000004 | 5926111303 | `1d75f9f34b95dde913d45cc9fdb3aac3` | `694c3a10b3d4b0476bce5e67533c843a` | 23021 |
| path+16000 | 48224000004 | 6849557612 | `1d0a8e037b557a453cb5933287bd9312` | `694c3a10b3d4b0476bce5e67533c843a` | 6656 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| dialog | wait_frame | 1010000011 | 20974 | 0 |
| picker | wait_frame | 31440000004 | 4260187446 | 0 |
| path | wait_frame | 32224494469 | 4379766280 | 74 |

Setup `fixoff`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000011 | 20954 | none | `694c3a10b3d4b0476bce5e67533c843a` | 0 |
| dialog+24000 | 25010000004 | 3254429144 | `1f497e93c65f7a55d6624305a0a325c9` | `694c3a10b3d4b0476bce5e67533c843a` | 32411 |
| picker+500 | 31940000004 | 4336837936 | `c1d0f28e409ed2437364fb7c8d349fbe` | `694c3a10b3d4b0476bce5e67533c843a` | 15018 |
| path+1000 | 33224000004 | 4536415339 | `8c832b5993d23ebcde7ce6c039038986` | `694c3a10b3d4b0476bce5e67533c843a` | 15104 |
| path+10000 | 42224000004 | 5946072489 | `466403e51d3086c8281af2a4ec594c76` | `694c3a10b3d4b0476bce5e67533c843a` | 32768 |
| path+16000 | 48224000011 | 5994730734 | `feef1cefdb2e3078a106af2d0ff3b70e` | `694c3a10b3d4b0476bce5e67533c843a` | 6656 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| dialog | wait_frame | 1010000011 | 20974 | 0 |
| picker | wait_frame | 31440000004 | 4260187446 | 0 |
| path | wait_frame | 32224500972 | 4379767301 | 74 |

The runs differ after the click on the branch (`path+10000`).
