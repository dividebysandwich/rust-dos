# Battle Chess (1991)

Interplay's Windows version of Battle Chess, a Win16 program from 1991
that asks for Windows 3.0. Its version is unknown, and so is whether it
has a patch.

## Setup

- `--arg game=DIR` is the folder with `CHESS.EXE`, `ALLCANM1`,
  `ALLCANM2`, `BATTLE.INI` and `BCHESS.HLP`, which `files.json` checks. It
  is C: in the machine, with an overlay, so a run changes nothing in it.

The scene uses `win16.conf`: the built-in Windows 98 SE on a 640x480
desktop of 256 colours, on an S3 Trio64. 20000 cycles, from 1995-04-11
12:34:56.

## Scene: first-move

    python fixtures/run.py fixtures/battle-chess-1991/first-move.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `CHESS.EXE`, from `[autoexec]`. It closes the notice
  about digitized sound, starts a game with File, New Game, and moves the
  king's pawn two squares. The computer answers with a move of its own.
- **What it shows:** the notice at 12 s, the title at 15 s, the File menu
  at 16 s, the board at 22 and 32 s, the pawn picked up at 34 s, the
  computer thinking at 40 s, and its move made at 46 and 58 s.
- **What it reaches:** the 16-bit GetCommError with port 0, which isn't
  open. The game calls it with PeekMessage in each pass of the loop that
  waits for a move.

Each stop answers the instructions that the host ran and idle skip's
counters (`idle_skip` in `/api/stats`). `instructions` is among the values
that `compare.py` compares, so it reports a build that skips more or less
of the waiting as different, though the machine's results are the same.

## Results

On Windows with `955fb30bd9c970a601573f223249c6a6dca14991`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 12000 | 12000000050 | 1836605 | `41ee4097d1bdeafd42f41f938a4f47dd` | `4be7a834e23ec392f10aba56e21ad219` |
| 15000 | 15000000000 | 61544174 | `cdb92ae8138e153b1ca6c574d8b5a109` | `012442c5b9bef0a8226bf43a5d76da72` |
| 16000 | 16000000050 | 61951651 | `433617017490d8f364d5032111ab0391` | `13ecc3be8792faf94cb626db550706ad` |
| 22000 | 22000000000 | 181368172 | `16de565c8e22b30204dd8892f180838b` | `c52884bb7307034bdc02e0f51e1759f7` |
| 32000 | 32000000000 | 381365442 | `16de565c8e22b30204dd8892f180838b` | `d7a053f8a240b802d2e30639af6a4373` |
| 34000 | 34000000000 | 421358302 | `0148578a77723f09fe2dbefd711ade79` | `2810f48499aa800842de6097d2210a83` |
| 40000 | 40000000000 | 539853158 | `6a7160e0117fa52a09beb7af0c8b36d4` | `5b7175b634ed391c12b51213ea2ee8dc` |
| 46000 | 46000000000 | 659786643 | `b8ee049e3c875b44b570ff0c5c86694a` | `1a3aad11d9c2b1c8836cbe234930ca44` |
| 58000 | 58000000000 | 899783373 | `b8ee049e3c875b44b570ff0c5c86694a` | `0b90dce17137f0966cde9c78a76998c8` |

The instructions the host ran up to each stop, and those that idle skip
took over, there and on main (`f69bb0662c6fdcd9399ad1a3598e73fc715aefeb`),
where GetCommError broke off each proof of the loop that waits for a move.
The pictures and the machine's results are the same on both.

| Stop (ms) | Run, main | Skipped, main | Run | Skipped |
|---|---|---|---|---|
| 12000 | 1966686 | 0 | 1966686 | 0 |
| 15000 | 61719902 | 0 | 2879182 | 58840720 |
| 16000 | 62127379 | 0 | 2893891 | 59233488 |
| 22000 | 181708327 | 0 | 7986627 | 173721700 |
| 32000 | 381705597 | 0 | 10262335 | 371443262 |
| 34000 | 421702357 | 0 | 10880439 | 410821918 |
| 40000 | 485012045 | 56572112 | 73111429 | 468472728 |
| 46000 | 592773473 | 68777104 | 77079199 | 584471378 |
| 58000 | 832770203 | 68777104 | 79838737 | 821708570 |
