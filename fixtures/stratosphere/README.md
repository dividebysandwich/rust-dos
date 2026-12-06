# Stratosphere: Conquest of the Skies (CD)

## Release and setup

The English CD of 1998 by Kodiak Interactive, one data track. The main
menu says "v1.00". No patch is applied. The disc's own setup installed
it on the emulator's built-in Windows 98 SE (Maximum Install) into
`C:\Program Files\Stratosphere`. `files.json` has the XXH3-128 of
`STRAT.EXE`, `SMACKW32.DLL`, `DEFAULT.STR` and the `REGISTRY.REG` that
the setup left at the root of C:, and of the disc's CUE sheet and its
track.

- `--arg game=DIR` is that C: drive, as the setup left it. The run puts
  an overlay on it.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. The game reads
  its films from it.

## Scene: flying

    python fixtures/run.py fixtures/stratosphere/flying.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `STRAT.EXE` from `[autoexec]`. Esc at 15, 18 and
  21 s skips the films. The plan then waits for the picture of the
  first menu (`menu`), and clicks Skip Tutorial at `menu`+2 s, Play Game
  at +5 s, Single Mission at +8 s and the Play Game button of the setup
  screen at +11 s: the first mission of Greyvale, The Crow Flies. The
  mission is on the screen at +32 s. At +50 s the plan holds B for
  200 ms, which puts the fortress in build mode, with its camera close
  over the fortress. From +58 s it holds Up (forward thrust), with Right
  from +68 to +70 s, and lets go at +78 s. The last stop is at +83 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 64 MB, the
  installed drive as C: with an overlay, and the disc as D:. 150000
  cycles, from 1998-06-01 12:00:00.
- **What it reaches:**
  - Direct3D 2's `DrawIndexedPrimitive` and Direct3D 1's execute
    buffers, each through `pipeline::draw`. The emulator's log adds up
    to 1,307,416 `IDirect3DDevice2_DrawIndexedPrimitive` calls and
    142,674 `IDirect3DDevice_Execute` calls by `menu`+83 s, about 24,000
    draws a second in the mission. A line such as `x57 more` stands for
    that many more calls. The indexed draws that the log gives in full
    have more indices than vertices (4 vertices and 6 indices, or 63
    and 366).
  - The game's Direct3D device draws in the emulator's software
    rasterizer, not on the Voodoo3's 3D engine: `video.voodoo.triangles`
    is 0 at every stop.
- **Limits:**
  - The mission isn't played: the fortress flies over the valley and
    meets nobody by the last stop. Nothing is saved or loaded.
  - The input in the mission comes at fixed times after `menu`, since
    its start shows no change of mode and its picture animates. A B
    pressed when the mission first shows, at `menu`+32 s, did nothing
    in a test run, so the plan presses it at +50 s.
  - The plan stays in build mode while it flies. A second press of B
    left build mode in some runs and not in others with the same input
    at nearly the same times, so the plan has none.

### Results

Builds: main at 3ce399dde and the branch of #3226 at 174f85616, release
builds, with the runner at 99061c99f, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. The two runs gave the same results.
The pictures show the first film at 15 s, the menu at `menu`+2 s, the
game modes at +8 s, the mission setup at +11 s, the mission at +32 and
+50 s, build mode at +54 and +58 s, and the fortress flying in build
mode at +68, +78 and +83 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000003 | 1818405271 | `64d6d5d488e6100f4a8a8de79e51bd41` | `3114a30e3f3643572da59abb6f97b4f4` | 23167 |
| 18000 | 18000000003 | 2264516372 | none | `2a60c328b26ec44eed83353e65df8870` | 28620 |
| 21000 | 21000539063 | 2377845878 | none | `35fe99c28230d4f416ba68d16fa3dfa7` | 10282 |
| menu+2000 | 23400000010 | 2383504381 | `7ff35596586b6899bb437be93a76582d` | `4809fd779c47684e5d021331c9eccbd0` | 4527 |
| menu+5000 | 26400643810 | 2385002117 | none | `8581c8dff8b241e1dcc9409032ee4d0d` | 4728 |
| menu+8000 | 29400000010 | 2390557730 | `b88a07c0a2940e4406d971729b192af8` | `fe429da2e05e73de9f0a2c39db709c20` | 6642 |
| menu+11000 | 32400488270 | 2423541809 | `b50b837f6948064dac714f1c3b90fe7f` | `054e9d48fca0c7382b85828c463fdde4` | 5161 |
| menu+32000 | 53400000010 | 4513204199 | `bae52fec9085ac8f56ad68451202c53b` | `45387166a2ad81c3d72ea523a37cf0e2` | 13732 |
| menu+50000 | 71400000010 | 5507225623 | `d781cbe99daeeeb79533d34a30ea1b46` | `3d13a8997227fc34d1c62b96022cda76` | 10595 |
| menu+54000 | 75400000010 | 5692412139 | `5f4353c085c9ab16e12872398f0e67b1` | `f7851ac8a2b404d46998bfe99bcb62b4` | 11092 |
| menu+58000 | 79400000010 | 5870369743 | `0980e67b7dfd27d6cf753cf8b5424f59` | `686f77a823ca4e3580817f167ef24f84` | 8219 |
| menu+68000 | 89400000010 | 6315662901 | `fe5357d05f921dc793f39690cf032a5e` | `9763779b0c87d3be402a32e4bf30e24e` | 17011 |
| menu+70000 | 91400000010 | 6412034352 | none | `5b110b0693223ff36ba3996e6aa285ce` | 14836 |
| menu+78000 | 99400067530 | 6794311416 | `a4c3906a39066aa0b95b2fdd3512b353` | `746de133edb94f3a36a65c460c0b2073` | 19089 |
| menu+83000 | 104400000003 | 7025511793 | `d1be668f62f98ca141fa9b34a1122b70` | `ff7f2a597b1400a8eda4908efe052e6f` | 14684 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 21400000010 | 2382862382 | 320 |
