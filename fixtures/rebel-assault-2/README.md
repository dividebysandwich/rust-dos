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
  the plan presses Space, which pauses it. Space at 96 s lets it go on,
  at 99 s pauses it again and at 102 s lets it go on, then Esc at 105 s
  ends it, and the flight is under way at 110 s. Each picture is taken
  before that stop's keys.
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
  faults that went wrong there: none is right. While paused, the game
  waits for a key in DOS (INT 21h AH=08h) and has its INT 09h handler
  only chain, and then has the handler keep the keys again. The pause
  ends only if DOS returns the Space after that handler ran for it.
- **Limits:** the flight isn't played.

### The pause on a real DOS

MS-DOS 7.1 (Windows 98 SE started to its DOS prompt) in 86Box 6.0, on the
`dos` preset of `tools/game_86box.py` with 32 MB, the same discs and the
same four files in `C:\REBEL2`. `serkey.asm` is a resident program that
takes scan codes from COM1 and has the keyboard controller deliver them
as IRQ 1, and `keys.py` sends them, so nothing is typed on the host's
desktop. `AUTOEXEC.BAT` ends with `C:\SERKEY.COM`, `D:` and
`REBEL2.EXE`, and the machine's `86box.cfg` gives COM1 a named pipe:

    [Ports (COM & LPT)]
    serial1_enabled = 1
    serial1_device = pipe

    [Named Pipe (COM) #1]
    mode = 1
    path = \\.\pipe\86Box\keys

With the launcher up, one run of

    python fixtures/rebel-assault-2/keys.py PIPE p wait:20000 \
        esc wait:6000 esc wait:5000 space wait:5000 \
        up wait:400 up wait:400 enter wait:6000 enter wait:6000 \
        up wait:400 up wait:400 up wait:400 up wait:400 up wait:400 \
        up wait:400 enter wait:13000 STEPS

with `STEPS` as in this table, each followed by `shot:PID:FILE`, gave:

| Keys | Picture |
|---|---|
| none yet | the briefing film plays |
| `space wait:3000` | paused |
| `wait:1000` | the same picture |
| `space wait:2000` | the film plays |
| `wait:1000` | a later scene of the film |
| `space wait:3000` | paused |
| `space wait:3000` | the film has gone on, and the screen is black |
| `esc wait:5000` | the flight |

### Results

Build: #3456's fix, built from the source of fd16e858b. The pictures show
the launcher at 25 s, the intro and the opening film at 45 and 51 s, the top
pilots at 56 s, the main menu and the pilot list to 69 s, the chapter list
at 75 and 79 s, the briefing film at 92 s, paused at 96 s, going on at 99 s,
paused at 102 s, going on at 105 s, and the flight at 110 s. On main at
d17e52a2a, without the fix, the briefing stays paused from 96 to 110 s, each
Space shows the film's next frame, and Esc changes nothing.
`/api/exceptions` has a total of 0 at every stop on both. With `dpmi=false`,
both do the same.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 25000 | 25000000000 | 2487714273 | `2826cf6cb8174971ee94a91db45da08a` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 45000 | 45000001290 | 4223117818 | `2c1f002f33ae6547e6e675851d958e6f` | `817e2dabacce0d02c3d34c942f331418` | 12421 |
| 51000 | 51000000140 | 4743421743 | `d181295cd3ac348a055e658d60820889` | `817e2dabacce0d02c3d34c942f331418` | 11857 |
| 56000 | 56000000000 | 5168548137 | `e725cb3ab3d90f53ca458357a39ab54c` | `817e2dabacce0d02c3d34c942f331418` | 9615 |
| 61000 | 61000000000 | 5602947120 | `f5f2a26b18a56642c27b484409ccaf7e` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 63000 | 63000001710 | 5776574498 | `07640f1b0482bd1ed47e5d97ce57fb8a` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 69000 | 69000000000 | 6299503025 | `af864fb0610711f9a274928dcc7ed1dd` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 75000 | 75000000000 | 6820687470 | `1835a1e35ca37a0042131d63c2c96b3d` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 79000 | 79000000000 | 7168788748 | `365845b78af1d1342429a2add5e6ac6b` | `817e2dabacce0d02c3d34c942f331418` | 0 |
| 92000 | 92000000000 | 8293103223 | `40b112b173ba9c089f0eed6911a26a78` | `817e2dabacce0d02c3d34c942f331418` | 9343 |
| 96000 | 96000000010 | 8302896536 | `161c7da597e84321cad8229151e843f5` | `817e2dabacce0d02c3d34c942f331418` | 3981 |
| 99000 | 99000001510 | 8561950745 | `79094807bcea9b96fa6fec2dc9ab4b22` | `817e2dabacce0d02c3d34c942f331418` | 5468 |
| 102000 | 102000000010 | 8572066545 | `8f1c39b9f43ce717450bf94c76dca284` | `817e2dabacce0d02c3d34c942f331418` | 4072 |
| 105000 | 105000000390 | 8830577140 | `0d64af1a72c5ccf4c2d1dd6d534fcc5f` | `817e2dabacce0d02c3d34c942f331418` | 6962 |
| 110000 | 110000001270 | 9256911826 | `9fd4826cc0564d5ea14886c2fa7be883` | `817e2dabacce0d02c3d34c942f331418` | 16969 |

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
