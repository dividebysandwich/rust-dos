# Star Wars: Rebel Assault II (CD, 1996 rerelease)

## Release and setup

The game runs from its two discs, the US rerelease dated January 25,
1996. Their images' XXH3-128 are in the files lists. The game keeps its
settings and pilots in `C:\REBEL2`, which its launcher makes on the
first start.

- `--arg disc1=FILE` and `--arg disc2=FILE` are the two discs' images
  (CUE sheets with one data track each), which are D: as one changer.
- `--arg configured=DIR` (pause scene) is a folder whose `REBEL2`
  holds the four files the launcher writes once it is set up:
  `REBEL2.CFG`, `REBEL2.PIL`, `REBEL2.PRF` and `REBEL2.PTS`.
  `pause.files.json` checks their hashes. To make them, start
  `REBEL2.EXE` from an empty C:, answer No when it offers to detect the
  hardware (#3591), set the sound card in its setup (these files have
  the Sound Blaster at 220h), and create a pilot. The run copies the
  folder and writes to the copy.
- `--arg game=DIR` (autodetect scene) is an empty folder, which is C:.
  `files.json` only checks that it has no `REBEL2\REBEL2.CFG`. The run
  copies it.

Both scenes use `setup.conf`: a Pentium with 32 MB and the S3 card,
with the emulator's default sound cards (an SB16 at 220h and a Gravis
UltraSound at 240h), 100000 cycles from 1996-01-25 12:00:00. The
autodetect scene also has `nodpmi.conf`, the same with `dpmi=false`, so
that the game runs under its own DOS/4GW in place of the built-in DPMI
host, and `fixoff.conf`, the same with `game_fixes=none` in place of
`game_fixes=rebel2-gus-port`, so that it runs the launcher as the disc
has it. It keeps `game_fixes_off=rebel2-gus-port` too, as a build
before #4713 doesn't read `none`: it warns of the line and applies
every fix.

## Scene: pause

    python fixtures/run.py fixtures/rebel-assault-2/pause.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg configured=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** `REBEL2.EXE` on D:. At 25 s the launcher is up and
  the plan presses P to play. It skips the intro and the opening film
  with Esc (45 and 51 s) and the top pilots with Space (56 s), moves up
  to Start Game in the main menu (61 s) and picks it and the pilot
  (63 and 69 s). In the chapter list it moves up to chapter 1 (75 s)
  and starts it (79 s). At 92 s the chapter's briefing film plays and
  the plan presses Space, which pauses it. It presses Space again at
  96, 99 and 102 s, then Esc at 105 s, and the last picture is at
  110 s. Each picture is taken before that stop's keys.
- **Setup:** `setup.conf`, with the configured folder as C: (copied)
  and the discs as D:. The answers are `activity.flips` from
  `/api/status` and `total` from `/api/exceptions`, and `audio_peak`
  is on.
- **What it reaches:** the launcher, the game under its DOS/4GW
  extender (or the built-in DPMI host, the default), its films and
  menus in 320x200, the briefing film with its sound, and the game's
  pause. The game runs threads that its timer handler switches between
  by loading another SS:ESP, and a thread calls real mode, so timer
  interrupts come in real mode while a protected-mode handler is on the
  client's own stack (#3456). `total` in `/api/exceptions` counts the
  faults that went wrong there: none is right.
- **Limits:** the briefing doesn't go on after the pause in any build
  tried, with the built-in host or with `dpmi=false`: each Space shows
  the next frame of the film and the pause holds (#3456). The scene
  doesn't reach a mission.

### Results

Build: the #3595 branch at a00de30a, going by the commit that is built
into the program. The log saved with the build shows all 22 of the
workspace's packages compiled from one checkout, and none reused. The
runner was at 98d9fa0e. The pictures show the launcher at 25 s, the
intro and the opening film at 45 and 51 s, the top pilots at 56 s, the
main menu and the pilot list to 69 s, the chapter list at 75 and 79 s,
the briefing film at 92 s and the paused briefing from 96 s.
`/api/exceptions` has a total of 0 at every stop. The same plan on main
at f60ed916 draws the same pictures with the same audio peaks, but its
total climbs from 72 at 96 s to 321 at 110 s (#3456).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 25000 | 25000000000 | 2489414062 | `2826cf6cb8174971ee94a91db45da08a` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 45000 | 45000000000 | 4228778752 | `485125c2f916b844f5130853ee1169dd` | `817e2dabacce0d02c3d34c942f331418` | 13554 |
| 51000 | 51000000000 | 4751098112 | `38ae39b492d89d07f4f57ea50fbbe4ef` | `817e2dabacce0d02c3d34c942f331418` | 11487 |
| 56000 | 56000000000 | 5178463151 | `e725cb3ab3d90f53ca458357a39ab54c` | `817e2dabacce0d02c3d34c942f331418` | 9611 |
| 61000 | 61000000000 | 5612866625 | `f5f2a26b18a56642c27b484409ccaf7e` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 63000 | 63000000000 | 5786949215 | `07640f1b0482bd1ed47e5d97ce57fb8a` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 69000 | 69000000000 | 6310022774 | `f884fcd7ba95756fb21e8144e9b3c55d` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 75000 | 75000000000 | 6832008847 | `20b14d6a1039e2f5e2ab6586c588acbb` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 79000 | 79000000340 | 7180693737 | `d95eb0f3b7c7de044781afe1c45e1e0b` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 92000 | 92000000000 | 8306485516 | `40b112b173ba9c089f0eed6911a26a78` | `817e2dabacce0d02c3d34c942f331418` | 9343 |
| 96000 | 96000000010 | 8314230736 | `bb756f03247e89c3418442e93365db1a` | `817e2dabacce0d02c3d34c942f331418` | 3981 |
| 99000 | 99000000010 | 8319850194 | `161c7da597e84321cad8229151e843f5` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 102000 | 102000000010 | 8326114929 | `3bb24870cb17db636527cfec788a3293` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 105000 | 105000000010 | 8332782825 | `360adac4bd2d062b1d41ca1f0cc0cffe` | `817e2dabacce0d02c3d34c942f331418` | 3698 |
| 110000 | 110000000010 | 8336186667 | `360adac4bd2d062b1d41ca1f0cc0cffe` | `817e2dabacce0d02c3d34c942f331418` | 0 |

## Scene: autodetect

    python fixtures/run.py fixtures/rebel-assault-2/autodetect.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** `REBEL2.EXE` on D: from an empty C:. At 20 s the
  launcher offers to detect the hardware and the plan answers Y. The
  pictures at 30 and 45 s show where detection ended.
- **Setup:** `setup.conf`, `nodpmi.conf` with `--setup nodpmi`, or
  `fixoff.conf` with `--setup fixoff`. The answer is `activity.flips`
  from `/api/status`.
- **What it reaches:** the launcher's hardware detection and its Gravis
  UltraSound code. As the disc has it, that code writes the mixer bits
  meant for port 240h to port 40h, PIT channel 0's counter, and so sets
  the timer to counts made from whatever the counter held (#3591). The
  launcher's timer handler then nests under a fast IRQ 0 until its stack
  overwrites its own data. The game fix `rebel2-gus-port` patches the
  launcher as DOS reads it, so that the code reaches port 240h, and the
  emulator logs a `[game fix] rebel2-gus-port` line when it does.
- **Limits:** without the fix, whether detection ends at the prompt or
  at an exit to DOS with code D1 depends on when the counter reads land,
  so on the cycle setting and the DPMI host, as it would on a real PC
  with a different CPU speed.

### Results

With `setup`, on a build with the fix (the #3624 branch at 134f9027,
going by the commit built into the program, its log showing rust-dos's
library and program compiled from that checkout), detection finishes and
the launcher asks whether to use high resolution. The runner was at
98d9fa0e.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 1989787129 | `2ac6ce067cd08f7067aee78b2f8dfc93` | `97e81c130ae1a5c9ab04fac1577def93` |
| 30000 | 30000000000 | 2973407608 | `0263e25ab2759a7ec619c6807d991866` | `97e81c130ae1a5c9ab04fac1577def93` |
| 45000 | 45000000000 | 4473070108 | `0263e25ab2759a7ec619c6807d991866` | `97e81c130ae1a5c9ab04fac1577def93` |

With `fixoff` on the same build, and with `setup` on main at 9756c20c,
which has no fix, the launcher exits to DOS with code D1 before the 30 s
stop, and the pictures at 30 and 45 s show the DOS prompt. The #3595
branch at a00de30a and main at f60ed916 gave the same results with
`setup`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 1989787129 | `2ac6ce067cd08f7067aee78b2f8dfc93` | `97e81c130ae1a5c9ab04fac1577def93` |
| 30000 | 30000000010 | 2100458122 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `97e81c130ae1a5c9ab04fac1577def93` |
| 45000 | 45000000010 | 2100476671 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `97e81c130ae1a5c9ab04fac1577def93` |

With `nodpmi`, on main at f60ed916, detection finishes and the
launcher asks whether to use high resolution:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000000 | 1989862768 | `94a927d983964e55c81623ed9c4b7f1c` | `97e81c130ae1a5c9ab04fac1577def93` |
| 30000 | 30000000000 | 2956838356 | `d62fb392d76076b57456937027f27d9d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 45000 | 45000000260 | 4447174207 | `d62fb392d76076b57456937027f27d9d` | `97e81c130ae1a5c9ab04fac1577def93` |
