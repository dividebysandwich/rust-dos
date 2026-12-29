# Magic: The Gathering

## Release and setup

The scene runs the game's shell from its CD (MicroProse, 1997, version
1.0), with the game installed. It takes two arguments:

- `--arg disc=FILE` is an `.iso` of the CD. Its XXH3-128 is in
  `files.json`. It is D: in the machine, a CD-ROM drive.
- `--arg installed=DIR` is the C: drive of the built-in Windows 98 SE
  after the CD's setup ran with its default choices (`C:\Magic`), with
  an overlay. `files.json` has the XXH3-128 of
  `Magic\Program\MAGIC.EXE`.

## Scene: intro

    python fixtures/run.py fixtures/magic-the-gathering/intro.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg disc=FILE --arg installed=DIR

- **What it runs:** `D:\AUTOPLAY\MTGSHELL.EXE`, the shell with the
  game's menu. At 40 s the plan clicks "Introduction", and the shell
  plays its movie with MCI and waits for it in a loop that asks
  `mciSendStringA("status ... mode")`, with no message pump. The other
  stops come every 10 s from 45 s to 125 s, while the movie plays.
- **Setup:** `svga.conf`, the built-in Windows 98 SE on `svga_s3`
  (checked at every stop), a Pentium II, 64 MB and a Sound Blaster 16.
  150000 cycles, from 1997-11-01 12:00:00.
- **What it reaches:** the idle skip on the movie's wait loop. The named
  answers are `/api/stats`'s `instructions` (what the CPU ran),
  `idle_skip.skipped` and `idle_skip.proofs`.
- **Limits:** audio goes to the null output, so the scene doesn't show
  what the movie sounds like, only the audio peak at each stop.

### Results

Builds: main at df6d02436, and the branch of pull request #2973 at
37c72d9ed. `cargo -v`'s output for each build shows that cargo compiled
all workspace packages from a checkout of that commit, with none
`Fresh`, and that it compiled `src/lib.rs` and `src/main.rs`.
`compare.py` finds the machine's results the same at all 10 stops:
emulated times, instruction counts, pictures and audio peaks. The named
answers differ: main runs every pass of the movie's loop after 40 s
(`idle_skip.skipped` stays at 615768600), and the branch skips them.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Main ran | Branch ran |
|---|---|---|---|---|---|
| 40000 | 40000000003 | 5667002176 | `ad9eb1f12e4eeb3552b9d6592fbcd736` | 5051516068 | 4215448898 |
| 45000 | 45001518756 | 6242011047 | `01feb3fe8cfaac67d7fce0b93a8c4627` | 5626525529 | 4313719760 |
| 55000 | 55001518756 | 7405857613 | `6baed73c2de9059a5595df8c9a32d560` | 6790372095 | 4442544162 |
| 65000 | 65001518756 | 8569704179 | `748bdc54ab59f7b363768a96378581be` | 7954218661 | 4514897499 |
| 75000 | 75001518756 | 9733550745 | `24141ac1ee122ac14587c354ad2d7d93` | 9118065227 | 4584726881 |
| 85000 | 85001518756 | 10897397311 | `792c8ec4be5332ba0f8585e4e0ed9b5a` | 10281911793 | 4648853009 |
| 95000 | 95001518756 | 12061243877 | `42b8742614e9d45fa7a4d8e82df1f64f` | 11445758359 | 4709815563 |
| 105000 | 105001518756 | 13225090443 | `16f59b5646fa1e81d25dca1c9aec8256` | 12609604925 | 4760371534 |
| 115000 | 115001518756 | 14388937009 | `a81fb2343ea6f7a310979abc63bcd530` | 13773451491 | 4808860426 |
| 125000 | 125001518756 | 15552783575 | `d333f9da7e3318c99a673c1eb439ff13` | 14937298057 | 4851458992 |

"Instructions" is the guest's instruction count at the stop, skipped
passes included. "Main ran" and "Branch ran" are `instructions` from
`/api/stats`. The pictures' hashes are the XXH3-128 of the saved PNGs.

## Scene: duel

    python fixtures/run.py fixtures/magic-the-gathering/duel.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg disc=FILE --arg installed=DIR

- **What it runs:** the shell again. The plan clicks "Duel" at 40 s,
  starts a duel with the settings it finds, and answers the coin toss
  and the ante. From 104 s the game waits for the player, who plays a
  card at 107 s.
- **Setup:** as for the intro.
- **What it reaches:** the idle skip on the duel's wait loop, which
  asks `GetExitCodeThread` and `PeekMessageA` in turn while the player
  thinks. The named answers are the intro's.
- **Limits:** as for the intro.

### Results

Builds: main at b38f7938d, and the branch of pull request #5609 at
7886cceac. `compare.py` finds the machine's results the same at all 8
stops: emulated times, instruction counts, pictures and audio peaks.
The named answers differ from 104 s on: main runs every pass of the wait
for the player, and the branch skips them.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Main ran | Branch ran |
|---|---|---|---|---|---|
| 40000 | 40000000003 | 5663242237 | `b443b3a6697eed0c530fa718173ff9f4` | 3411776615 | 3411776615 |
| 50000 | 50000000010 | 5930750484 | `70e4569a0cd38f8a1b9abaf82706427a` | 3673987365 | 3673987365 |
| 80000 | 80000000010 | 5958766522 | `55447b1c5f7e1d939d8786822abe230d` | 3702086215 | 3702086215 |
| 95000 | 95000000010 | 6067854557 | `7885a2bfcc1f73ebbb2f260575e856d8` | 3811402550 | 3811402550 |
| 104000 | 104000000003 | 7404369152 | `c79df11081b86917aca0893ac477eb74` | 5148003411 | 3830589157 |
| 107000 | 107000000003 | 7854362992 | `c79df11081b86917aca0893ac477eb74` | 5597997251 | 3830836817 |
| 109000 | 109000000003 | 8153924572 | `c0b82f9d9ab5f3c5b6a8daafe8a535b0` | 5897586727 | 3831392649 |
| 112000 | 112000000003 | 8603918412 | `c0b82f9d9ab5f3c5b6a8daafe8a535b0` | 6347580567 | 3831643429 |

"Instructions" is the guest's instruction count at the stop, skipped
passes included. "Main ran" and "Branch ran" are `instructions` from
`/api/stats`. The pictures' hashes are the XXH3-128 of the saved PNGs.
