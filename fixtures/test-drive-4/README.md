# Test Drive 4 (1997)

## Release and setup

The CD, installed with its own setup on the built-in Windows 98 SE. The
publisher's update to 1.2 isn't installed. `files.json` has the XXH3-128
of `TD4_3DFX.EXE`, of the game's program `3.EXE`, and of the disc's CUE
sheet and its BIN.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\TEST DRIVE 4` and `REGISTRY.REG`. It is C: in the machine, with
  an overlay.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:, with its audio
  tracks.

## Scene: race

    python fixtures/run.py fixtures/test-drive-4/race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

The built-in Windows 98 SE, a Voodoo3, `pentium_ii`, 64 MB, 150000
cycles, from 1999-06-01 12:00:00.

- **What it runs:** `TD4_3DFX.EXE` from power-on. Enter every 3 s from
  30 s takes the films and the menus' first choices, and at 64 s the
  gearbox. The camera flies in at `intro-1` and `intro-2`, and from
  `start` the car drives with the throttle held for 15 s.
- **Setups:** `voodoo3` draws in software, the same on every host.
  `voodoo3-opengl` draws on the host's GPU, as in play.
- **What it reaches:** a race at 640x480 through the built-in Glide 2.
  The game reads two pixels of the back buffer twice in a frame, to see
  whether the sun shows. With OpenGL each such read waits for the GPU,
  unless software draws the buffer too.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at b80ed71ac. One run of each setup, from power-on without the
state cache.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `language` | 48001458730 | 2301894917 | `d8f10eb6e45929ff0070045b00dd5070` | 175 | 0 |
| `main-menu` | 51005526116 | 2347401698 | `0e5c635c64b0e5ee803ee5e0cf90053b` | 355 | 0 |
| `race-menu` | 54000000010 | 2396083789 | `26cc516b5ed9acf07e9fa865a03c4e66` | 534 | 0 |
| `track` | 57000000010 | 2460614045 | `1adda0e8cfc7cf2ae9e1c1d9881c0d4c` | 714 | 0 |
| `car` | 60000000010 | 2465544584 | `f3ead68aa2ff1929ecaa4a21cd57f769` | 894 | 0 |
| `transmission` | 64000772170 | 2512960753 | `8fda6db349844b9707f0aebbd2343351` | 1134 | 0 |
| `intro-1` | 66500000003 | 2682103864 | `4648d71765fb9d5c1f7b4d428c1ff7e9` | 1283 | 94695 |
| `intro-2` | 68000000003 | 2844045167 | `24cad4c60c204fc46af1b516fb1a9d2b` | 1373 | 237845 |
| `start` | 69000000003 | 2975265985 | `c72451c099b2f8566b3584250efd0979` | 1433 | 361996 |
| `race-1` | 74002015543 | 3218285109 | `7adf993acc8c7d38187a85aa94cf1922` | 1733 | 465896 |
| `race-2` | 84000000003 | 3686721305 | `f502ad4d0264c100f586f2fe993bcf8a` | 2332 | 671721 |
| `end` | 85000000003 | 3734162266 | `b723e6ea209ab99ad72476eddea7d513` | 2392 | 691929 |

`voodoo3-opengl`, on a GeForce RTX 4080. Its pictures are the GPU's, so
no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs |
|---|---|---|---|---|---|---|
| `language` | 48001458730 | 2301894917 | 175 | 0 | 4 | 1 |
| `main-menu` | 51005526116 | 2347401698 | 355 | 0 | 4 | 1 |
| `race-menu` | 54000000010 | 2396083789 | 534 | 0 | 4 | 1 |
| `track` | 57000000010 | 2460614045 | 714 | 0 | 4 | 1 |
| `car` | 60000000010 | 2465544584 | 894 | 0 | 4 | 1 |
| `transmission` | 64000772170 | 2512960753 | 1134 | 0 | 4 | 1 |
| `intro-1` | 66500000003 | 2682103864 | 1283 | 94695 | 85755 | 7 |
| `intro-2` | 68000000003 | 2844045167 | 1373 | 237845 | 85755 | 7 |
| `start` | 69000000003 | 2975265985 | 1433 | 361996 | 88888 | 13 |
| `race-1` | 74002015543 | 3218285109 | 1733 | 465896 | 172679 | 13 |
| `race-2` | 84000000003 | 3686721305 | 2332 | 671721 | 379103 | 13 |
| `end` | 85000000003 | 3734162266 | 2392 | 691929 | 399371 | 13 |
