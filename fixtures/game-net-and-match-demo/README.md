# Game, Net & Match! demo (1998)

## Release and setup

Blue Byte's demo of Game, Net & Match!, from `NEWS\DEMOS\GNM` on the CD
of Battle Isle: The Andosia War (2000). It is installed with its own
`SETUP.EXE` on the built-in Windows 98 SE, in the default folder,
`C:\Bluebyte\GAME, NET & MATCH!`, with "None" for 3D hardware
acceleration. The game's version is unknown. `files.json` has the
XXH3-128 of the program, its libraries, its settings as the setup left
them and the install's `REGISTRY.REG`.

- `--arg game=DIR` is the C: drive with that install, before the demo's
  first start. The run writes to an overlay, so the folder doesn't
  change. No disc is needed.

## Scene: match

    python fixtures/run.py fixtures/game-net-and-match-demo/match.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `GNM.EXE` from `[autoexec]`. The plan waits for the
  main menu and clicks Start, waits for the two players' page and clicks
  Ok, and presses Space every 8 s in the match to serve.
- **Setup:** `voodoo3.conf`, a Voodoo3 on the built-in Windows 98 SE, a
  Pentium II with 128 MB. The game draws in software through DirectDraw,
  and the card in software too, so the pictures are the same on every
  host. 150000 cycles, from 2000-11-01 12:00:00.
- **What it reaches:** MSVCRT's `__RTDynamicCast`, called while the court
  is drawn: 450,734 calls by the last stop, counted from the
  `MSVCRT.__RTDynamicCast` lines of `emulator.log` and their "more"
  lines.
- **Limits:** the player only serves. One minute of a match on grass.

### Results

Build: main at 042a5a6aa. One run from power-on, without the state cache.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000002610 | 29214575 | none | `0104b25c69c277ae91d0ad707f677206` | 0 |
| menu+1000 | 8520000003 | 312878584 | `43f86ddd8fda42986666d6bfb4523c79` | `fb542da4d869d5de6393c449838213df` | 16384 |
| players+1000 | 9670000010 | 407848257 | `0d60f93360501b667de8fbf532119d85` | `6530f56db24f080a1949ed58455c80bd` | 16384 |
| players+16000 | 24670000010 | 2385265529 | `abf77649c5e270f8b4c3273ebba19ba1` | `2407d251723b27c40f9f8635635fc6d1` | 16384 |
| players+24000 | 32670000010 | 3180133743 | `ec1c3c9a0f5f42336dd74f41d819105a` | `d66b84d1643b920c59b19c2322860f6b` | 29440 |
| players+32000 | 40670000003 | 3974371803 | `215909f6397f5ce4395665a7113567ae` | `f91081f78ca2b03e2915cbf8fbaef3f3` | 29952 |
| players+40000 | 48670000003 | 4777839713 | `d71970398593528406570242726fc4a7` | `af9b2f29ed715a33ea166b4223fc0588` | 29440 |
| players+48000 | 56670000003 | 5553369140 | `90b451314519b330202836dea39984cf` | `9b81bbcc178e65aa6b9f7f9b8e45f87f` | 29440 |
| players+56000 | 64670000010 | 6364449503 | `b58933f6c3eb741ec3ae8b72e43a4621` | `24312d7931d7ecdffabbad7ef08f8044` | 29696 |
| players+64000 | 72670000003 | 7206302889 | `a6ce206ea3e857ce5bf42ea6ba9d3809` | `aeb8d1928307ef9a7c889cde26909555` | 29952 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 7520000010 | 259712791 | 6510 |
| players | wait_frame | 8670000010 | 323529130 | 40 |
