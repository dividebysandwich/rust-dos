# Biosys

## Release and setup

The version of `BIOSYS.EXE` is unknown: it wasn't confirmed. Its
XXH3-128, and those of the second disc's sheet and track, are in
`files.json`.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `PROGRAM FILES\JUMPSTART SOLUTIONS\BIOSYS` in it.
- `--arg disc=FILE` is the game's second disc, a CUE sheet with its
  track beside it, which is D:.


## Scene: game

    python fixtures/run.py fixtures/biosys/game.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `BIOSYS.EXE` from power-on. Escape at 12 s skips the
  opening, and a click at 20 s picks "new game" in the menu. The stops
  with pictures are from 16 to 90 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, `svga_voodoo3`
  drawn in software (`video.voodoo.opengl` is false at every stop),
  `pentium_ii`, 64 MB, and the install as C: with an overlay. 200000
  cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the game in play from 24 to 90 s. It draws with
  DirectDraw alone and flips about 60 times a second. From 24 s on it
  has 25 plain system-memory surfaces (`DDSCAPS_OFFSCREENPLAIN |
  DDSCAPS_SYSTEMMEMORY`, in `/api/win32/ddraw`).
- **Limits:** nothing is pressed after the click, so nobody moves. The
  emulator keeps up with the game at these settings, so the scene's
  frame rate is the game's own.

### Results

Build: #2486 at 025b48ae (XXH3-128 of the program
`485bec3a86df7cc5db61286cc377d456`), with the runner at 96d2f7d3. The
log saved with the build shows rust-dos compiled from one checkout.
One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 12000 | 12000000000 | 2364655735 | none | `7e06f53537461e47dbe579f961de0512` |
| 16000 | 16000000000 | 3162607493 | `d801a307012825a1ea27a36f167e4824` | `96b5c389556791474211f06c947f2320` |
| 20000 | 20000000000 | 3962596543 | `d801a307012825a1ea27a36f167e4824` | `96b5c389556791474211f06c947f2320` |
| 24000 | 24000000005 | 4633621106 | `dfcceefe75c287e749dbd97e13b0e8a6` | `be36043fc8e488e467d443db648aa2c5` |
| 26000 | 26000000000 | 4888047489 | `cf93f7a8ffa051df4e13945cf72fc4aa` | `5d316c45bca4d10f563426e6314d6595` |
| 30000 | 30000000000 | 5394510720 | `28218f4b572e677f7ec095ac2e915758` | `a59811105b3640c571e0ebc17637bd89` |
| 40000 | 40000000005 | 6656601214 | `2146485c189f07d3c752601112d7c1c7` | `5fb726951dbfc7319ecb3c9fa27501ff` |
| 50000 | 50000000000 | 7916023088 | `e5963069a51e99567b570542981f077f` | `2ced56568e0ec95af04a497a120cde4a` |
| 60000 | 60000000000 | 9176342961 | `4ccdf9a8a72e2f24e59d2a51870dd220` | `405b3931e0aa59014fcbfbef15e2603b` |
| 70000 | 70000000000 | 10437545493 | `82c3b67963dd85caa8b10b3b81bfe912` | `ce59db6640e8ceea376ab42f81bc5534` |
| 80000 | 80000000000 | 11697857928 | `abdb429a31e9b407f531614ae6c63631` | `fa781a5eec4c0e0fce40d0b759211cbe` |
| 90000 | 90000000005 | 12959384703 | `d86f2c1ed069e493955e2934074ed01c` | `8196d1cd5e8122a614f0d5e206d68cf9` |

Main at 31a96938 (`b28b0d9dc4ac051cb8e0f812f40471c5`) gives the same
results at 12 s. Its instruction counts are 3 lower at 16 and 20 s, and
from 24 s 0.5 to 4.7 million lower, one flip behind, with other pictures
from 24 to 90 s. Its 25 plain system-memory surfaces are at page
addresses. Where the counts part is in #2486's description.
