# Syndicate Wars

## Release and setup

The scene runs the Windows version from the Japanese CD (1997), with the
game installed. It takes two arguments:

- `--arg disc=CUE` is the CD's `.cue` file, beside its four track files.
  `files.json` has the XXH3-128 of each. It is D: in the machine, a
  CD-ROM drive.
- `--arg game=DIR` is the C: drive after the CD's setup ran with its
  default choices (`C:\GAMES\SYNWARS`), with an overlay. `files.json`
  has the XXH3-128 of `SYNWARSW.EXE`.

## Scene: quit

    python fixtures/run.py fixtures/syndicate-wars/quit.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** `SYNWARSW.EXE`. Escape at 35 s ends the opening
  film, and the plan chooses the menu's last entry, which leaves the
  game, at 46 s. The stops from 46.5 s to 50 s follow the way out.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE with the
  Japanese locale on `svga_voodoo3` (checked at every stop), a
  Pentium II, 64 MB and a Sound Blaster 16. 150000 cycles, from
  1997-11-01 12:00:00.
- **What it reaches:** on its way out the game waits for a thread to end
  in a loop of `GetExitCodeThread` alone. `/api/status`'s `shell_idle`
  shows when the prompt is back. The other named answers are
  `/api/stats`'s `instructions`, `idle_skip.skipped` and
  `idle_skip.proofs`.
- **Limits:** the card's 3D part isn't used. Audio goes to the null
  output, so only the audio peak at each stop is compared.

### Results

Builds: main at b38f7938d, and the branch of pull request #5609 at
7886cceac. `compare.py` finds the machine's results the same at all 10
stops: emulated times, instruction counts, pictures and audio peaks.
The named answers differ from 46.5 s on: main runs every pass of the
wait for the thread, and the branch skips them.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Main ran | Branch ran |
|---|---|---|---|---|---|
| 35000 | 35000000003 | 5212951824 | `e3d31a2082c0bd58677c2c2d0f693386` | 511274720 | 511274720 |
| 45000 | 45000000010 | 5333508103 | `7861d3399030c37b85f589964c32452c` | 722597876 | 722597876 |
| 46000 | 46000000010 | 5345068090 | `2b8bfa7ec6458b52cefa27997abfa017` | 743412342 | 743412342 |
| 46500 | 46500000003 | 5367718445 | `b51a10493295171c22c46cedc2200d9a` | 766911862 | 763370012 |
| 46800 | 46800000003 | 5412717773 | `b51a10493295171c22c46cedc2200d9a` | 811911190 | 763379500 |
| 47100 | 47100000010 | 5452100171 | `7c0061be56218647bd1b1bb9562e9c43` | 851293588 | 763401368 |
| 47400 | 47400000010 | 5452100549 | `7c0061be56218647bd1b1bb9562e9c43` | 851293966 | 763401746 |
| 47700 | 47700000010 | 5452100914 | `6765be65e9a2901e39e3098825b040a4` | 851294331 | 763402111 |
| 48000 | 48000000010 | 5452101292 | `7c0061be56218647bd1b1bb9562e9c43` | 851294709 | 763402489 |
| 50000 | 50000000010 | 5452103760 | `7c0061be56218647bd1b1bb9562e9c43` | 851297177 | 763404957 |

"Instructions" is the guest's instruction count at the stop, skipped
passes included. "Main ran" and "Branch ran" are `instructions` from
`/api/stats`. The pictures' hashes are the XXH3-128 of the saved PNGs.
