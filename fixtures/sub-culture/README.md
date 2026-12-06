# Sub Culture (1997)

## Release and setup

Sub Culture (Criterion Studios / Ubi Soft), the US CD, installed with
the disc's own setup on the built-in Windows 98 SE and updated with
Criterion's patch 1.16. The scene runs the 3dfx program, `SC3DFX.EXE`.
The XXH3-128 of the program, of the install's `REGISTRY.REG` and of the
disc image are in `files.json`. Nothing else in the install is, so
another install can give other results.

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
  10, 15 and 18 s, at the menu's click, and 4, 9 and 15 s after the
  menu's start, in the mission.
- **Setup:** `opengl.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  with OpenGL, `pentium_ii`, 128 MB, the install as C: with an overlay,
  and the disc as D:. 150000 cycles, from 1999-06-01 12:00:00. The
  renderer is checked, and the Voodoo's counters saved, at every stop.
- **What it reaches:** Glide through the Voodoo3: triangles in the
  logos and the mission, and writes to the linear frame buffer through
  the pixel pipeline (`grLfbLock` with the pipeline on) in the Criterion
  logo, the menus and every frame of the mission. With OpenGL these
  writes read the colour and depth buffers back from the GPU, which the
  answers count (`gpu_read_backs`, `gpu_partial_reads`,
  `gpu_read_rows`, #3305).
- **Limits:** the mission's pictures are of the start of its first
  level with no input after the click. The menu's wait is on the game's
  code, so a build where the game takes another path there doesn't
  meet it, and the run ends as incomplete.

### Results

RESULTS
