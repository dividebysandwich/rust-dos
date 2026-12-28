# Test Drive 4 (1997)

## Release and setup

The CD's version 1.0, installed with its own setup on the built-in
Windows 98 SE. The publisher's update to 1.2 isn't installed.
`files.json` has the XXH3-128 of `TD4_3DFX.EXE`, of the game's program
`3.EXE`, of the install's `REGISTRY.REG`, and of the disc's CUE sheet and
its BIN.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\TEST DRIVE 4` and `REGISTRY.REG`. It is C: in the machine, with
  an overlay.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:, with its audio
  tracks.

## Scene: race

    python fixtures/run.py fixtures/test-drive-4/race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The built-in Windows 98 SE, a Voodoo3, `pentium_ii`, 64 MB, 150000
cycles, from 1999-06-01 12:00:00.

- **What it runs:** `TD4_3DFX.EXE` from power-on. Enter ends the film
  at 30 s, then each notice and menu once its picture is there, with the
  first choice in each. The camera flies in at `intro-1` and `intro-2`.
  From `start` the car drives with the throttle held for 15 s, seen from
  behind.
- **Setups:** `voodoo3` draws in software, the same on every host.
  `voodoo3-opengl` draws on the host's GPU, as in play.
- **What it reaches:** a race at 640x480 through the built-in Glide 2.
  While the sun can show, the game reads two pixels of the back buffer
  twice in a frame to see whether it does. With OpenGL each such read
  waits for the GPU, unless software draws the buffer too. The counts of
  the read backs show where that happens.
- **Limits:** at 60 frames a second, version 1.0 starts the race with the
  camera just above the car. The plan presses F4 five times for the view
  from behind, as docs/compatibility.md tells a player to. The game fix
  for the camera is for version 1.2, so `game_fixes` is `none`.

### Results

Build: main at b80ed71ac. One run of each setup, from power-on without the
state cache.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `notice-1` | 34810000003 | 706056626 | `c3c540239402a22036fb6afdea3c68ba` | 11 | 0 |
| `notice-2` | 37890000003 | 1160115441 | `0ceb74d732f82e60f3982c4d7e651c11` | 17 | 0 |
| `notice-3` | 40980000003 | 1615637593 | `21dab6bb2dbda801eebeecb7f9ca9dc5` | 23 | 0 |
| `language` | 46033000010 | 2295061044 | `d8f10eb6e45929ff0070045b00dd5070` | 57 | 0 |
| `main-menu` | 46720000010 | 2306757371 | `0e5c635c64b0e5ee803ee5e0cf90053b` | 98 | 0 |
| `race-menu` | 47402253023 | 2319261419 | `26cc516b5ed9acf07e9fa865a03c4e66` | 139 | 0 |
| `track` | 48080000003 | 2335140471 | `1adda0e8cfc7cf2ae9e1c1d9881c0d4c` | 180 | 0 |
| `car` | 48770000010 | 2339793452 | `f3ead68aa2ff1929ecaa4a21cd57f769` | 221 | 0 |
| `transmission` | 49453718996 | 2349069688 | `8fda6db349844b9707f0aebbd2343351` | 262 | 0 |
| `intro-1` | 51453000003 | 2479550975 | `5e15fe0e76494c6332563fb93e2407c4` | 381 | 67838 |
| `intro-2` | 52953000003 | 2611849030 | `aa37a1994ec953eb6ec412e5d903285e` | 471 | 170864 |
| `start` | 54953000003 | 2835156655 | `dbf0dcbf00097894d828476e714bf0de` | 591 | 372145 |
| `race-1` | 61957322443 | 3685902595 | `694440ec21abcb927286c18f0d66fab6` | 1011 | 1211980 |
| `race-2` | 69953000003 | 4516431194 | `6a1a9184e42767045fc734830d763f02` | 1490 | 1976478 |
| `end` | 70953000003 | 4596883268 | `ecd8ffa25bce3f582730f32195200b43` | 1550 | 2055963 |

`voodoo3-opengl`, on a GeForce RTX 4080. Its pictures are the GPU's, so
no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs |
|---|---|---|---|---|---|---|
| `notice-1` | 34810000003 | 706056626 | 11 | 0 | 4 | 3 |
| `notice-2` | 37890000003 | 1160115441 | 17 | 0 | 4 | 3 |
| `notice-3` | 40980000003 | 1615637593 | 23 | 0 | 4 | 3 |
| `language` | 46033000010 | 2295061044 | 57 | 0 | 4 | 3 |
| `main-menu` | 46720000010 | 2306757371 | 98 | 0 | 4 | 3 |
| `race-menu` | 47402253023 | 2319261419 | 139 | 0 | 4 | 3 |
| `track` | 48080000003 | 2335140471 | 180 | 0 | 4 | 3 |
| `car` | 48770000010 | 2339793452 | 221 | 0 | 4 | 3 |
| `transmission` | 49453718996 | 2349069688 | 262 | 0 | 4 | 3 |
| `intro-1` | 51453000003 | 2479550975 | 381 | 67838 | 67952 | 3 |
| `intro-2` | 52953000003 | 2611849030 | 471 | 170864 | 85751 | 9 |
| `start` | 54953000003 | 2835156655 | 591 | 372145 | 136253 | 9 |
| `race-1` | 61957322443 | 3685902595 | 1011 | 1211980 | 151363 | 23 |
| `race-2` | 69953000003 | 4516431194 | 1490 | 1976478 | 151363 | 23 |
| `end` | 70953000003 | 4596883268 | 1550 | 2055963 | 151363 | 23 |

## Scene: after-film

    python fixtures/run.py fixtures/test-drive-4/after-film.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `TD4_3DFX.EXE` from power-on, with no input, through
  the opening film to the first notice. The screen is black at `black-1` to
  `black-3`.
- **What it reaches:** after the film the game calls `grSstVRetraceOn` in a
  loop for about a second (#5411), before `notice-1`. `/api/stats`'
  `idle_skip` counts the instructions `idle_skip` leaves out there. The plan
  doesn't save them, as they differ between builds that show the same.

### Results

Build: main at 6a0aa8613. One run from power-on without the state cache.
The branch of #5411 gives the same pictures, instructions and flips.

| Stop | Emulated time (ns) | Instructions | Flips |
|---|---|---|---|
| `black-1` | 34000000010 | 98112 | 0 |
| `black-2` | 36500000010 | 102572 | 0 |
| `black-3` | 37500000003 | 127615062 | 1 |
| `notice-1` | 39000000003 | 349275290 | 5 |
| `notice-2` | 42000000003 | 790183897 | 11 |
