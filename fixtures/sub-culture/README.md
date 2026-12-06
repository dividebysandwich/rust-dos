# Sub Culture (1997)

## Release and setup

Sub Culture (Criterion Studios / Ubi Soft), the US CD, installed with
the disc's own setup on the built-in Windows 98 SE and updated with
Criterion's patch 1.16. The scene runs the 3dfx program, `SC3DFX.EXE`.
The XXH3-128 of the program, of its data file `SC3DFX.SCG`, of the film
library `SMACKW32.DLL`, of `LANGUAGE.CFG` (which picks the game's
language), of the install's `REGISTRY.REG` and of the disc image are in
`files.json`. Nothing else in the install is, so another install can
give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Criterion Studios\Sub Culture` and the
  setup's `REGISTRY.REG` in it.
- `--arg disc=FILE` is the game's CUE sheet, with its twelve tracks
  beside it, which is D:.

## Scene: run

    python fixtures/run.py \
        fixtures/sub-culture/run.plan.json \
        --setup opengl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SC3DFX.EXE`. The Ubi Soft and Criterion logos
  play, then the intro film, which Esc skips at 15 s. The title screen
  loads the game and goes on to the main menu by itself. A wait for
  the menu's start (the code after its call of `joyGetDevCapsA`, at
  00462378) times the rest: 1 s after it, the mouse moves onto NEW
  GAME and clicks it, and the first mission starts. Pictures at 3, 4,
  10 and 15 s, at the menu's click, and 4, 9 and 15 s after the menu's
  start, in the mission. No stop has a fixed time between the Esc and
  the menu, so a build that reaches the menu sooner or later still
  runs the whole scene.
- **Setup:** `opengl.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  with OpenGL, `pentium_ii`, 128 MB, the install as C: with an overlay,
  and the disc as D:. 150000 cycles, from 1999-06-01 12:00:00. The
  renderer is checked, and the Voodoo's counters saved, at every stop.
- **What it reaches:** Glide through the Voodoo3: triangles in the
  logos and the mission, and writes to the linear frame buffer through
  the pixel pipeline (`grLfbLock` with the pipeline on) in the Criterion
  logo, the menus and every frame of the mission. In a live run with
  OpenGL these writes read the colour and depth buffers back from the
  GPU (#3305), which `gpu_read_backs`, `gpu_partial_reads` and
  `gpu_read_rows` count.
- **Limits:** with `--deterministic`, OpenGL draws what the card
  records (`video.voodoo.opengl` is true at every stop), but the card
  has no link to the GPU: the pixel pipeline's writes read the buffers
  in the card's memory, which its own rasteriser draws, and the
  pictures come from that memory. So the read-back counters in the
  answers stay 0 here. The scene gives the path's pictures, and a count
  of the read-backs needs a live run at the same settings ("Checks that
  can't be deterministic" in `docs/test-resources.md`). The Esc at 15 s
  is at a fixed time, which the intro film takes whenever it plays: a
  build that starts or ends the film several seconds away from that
  time sends it elsewhere. The mission's pictures are of the start of
  its first level with no input after the click. The menu's wait is on
  the game's code, so a build where the game takes another path there
  doesn't meet it, and the run ends as incomplete.

### Results

One run on main dd5c8f0d1 (XXH3-128 of the program
`9295dace5eef22b10a44e2beec40e522`), from power-on. The named answers'
hash covers the `/api/status` values that the plan names. The Voodoo
has drawn 4 triangles at 3 s, 1696 at the menu and 872384 at the last
stop, with 1115 flips there.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 3000 | 3000000003 | 449001360 | `3e9a8282362954a9ac45984348cef3c0` | `2af7704080b029950c8e6796cd0c3483` |
| 4000 | 4000000003 | 598540376 | `7617c62f80d877db83a50eb01b6724b0` | `39b6d2c1d5c3f580ced63f04bd34deb5` |
| 10000 | 10000000003 | 1496268245 | `df19948462c8184bb3f1689d56f1974c` | `36cb4e3f4a0a5826dafc46fa430bf4d9` |
| 15000 | 15000000003 | 2243282195 | `040646983427912cb17290aae0b24a3f` | `af4010ca6ecc0e039da9d897f2385c67` |
| 18000 | 18000000003 | 2690198589 | `8981c683bd4e9c19c5e8c5d469a3fe75` | `eba1cb29ff5fcc91ceb58e1a94573055` |
| menu+1000 | 20450000010 | 2927479464 | `8a5351f4ed9276af3287913966370d83` | `b862043e192e1258a70a78885b69396c` |
| menu+4000 | 23450000003 | 3252109810 | `066ce972420e44e9be4fc94d61d0bf7f` | `0f6d27ab2fe78536c20bc365bb55a07d` |
| menu+9000 | 28450000003 | 3894223982 | `7df362a0f138da526cc00faf45df22b1` | `5e01393c0911b06cd3ccedb0beb6303e` |
| menu+15000 | 34450000003 | 4642638059 | `8f5cecc72ba65d18de16d61210e71318` | `1f3291a14cb0a0750f409aa9dc78e7d3` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_address | 19450000003 | 2906211196 | 4370 |
