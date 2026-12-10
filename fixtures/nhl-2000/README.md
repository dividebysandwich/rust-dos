# NHL 2000 (1999)

## Release and setup

The USA alternate rerelease CUE/BIN has one `MODE1/2352` track and the
volume `NHL_2000`. The game executable version is unknown. Mount the
original CUE read-only on D: and install from `D:\AUTORUN.EXE` on the
built-in Windows 98 SE. Choose Typical and the default destination and
program group. Accept the desktop shortcut, acknowledge the DirectX
version message, choose Register Later, and finish setup. Keep the C:
folder as setup leaves it, before the game's first start: the plan
starts the game for the first time.

- `--arg installed=DIR` is the C: folder from setup, with
  `Program Files\EA SPORTS\NHL 2000` and `REGISTRY.REG`. The runner
  makes a writable copy.
- `--arg disc=FILE` is the original CUE sheet with its BIN beside it.
  The runner mounts it read-only as D:, where the game's CD check
  reads it.

The scene uses built-in Windows 98 SE, Voodoo3 with its software
renderer, Pentium II, 128 MB and a US keyboard. It starts at
2000-01-03 12:00:00 with 100000 cycles.

## Scene: opening

```sh
python fixtures/run.py fixtures/nhl-2000/opening.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc=FILE
```

`NHL2K.EXE` starts from power-on. The plan skips the rest of the opening
movie with Esc at 25 s and waits for the title image. It selects
Exhibition once the main menu has had time to appear, assigns the
keyboard to Dallas and advances past the lineup. The early-play stop
switches skaters and holds Right.

The 640x480 rink, skaters and boards draw through the built-in
GLIDE3X.DLL. The plan checks the Voodoo3 renderer and collects triangle
counts, bus writes and Win32 call counts. The triangle counter rises
from 3,935,786 to 5,240,109 between 119.93 and 131.93 s: 1,304,323
triangles during 12 emulated seconds of play.

### Results

Release build: `f60ed916b33cf9e61c713418b7add1e593f50e8e`.
The shared Windows executable's XXH3-128 is
`1aaf849a001b7a91a46cfbaf09c59cda`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 25000 | 25000000000 | 2042098722 | `66e64fddd185388ba35547ca43d08301` | `136ec68b2498ec1b867d2413579663b4` |
| title+0 | 31930000000 | 2732859234 | `4d1838b413ba6dab51a632adbb59fe2b` | `e9bbef3a1e2493c717db42219a50a2b2` |
| title+10000 | 41930000000 | 3626076576 | `469debbad3a5ffafbed6c132ffa47bc0` | `8bf4a9913aa7cabb886e472d32ef7e2c` |
| title+16000 | 47930000000 | 4163404032 | `6a3213eb56faa55f825d62c681b8ae40` | `0cf794eab99c961f38d1f9e3eaddea69` |
| title+22000 | 53930000000 | 4702903691 | `d5830163294337b1b775000ebfd61efc` | `81024915867486300f8e667416ac0365` |
| title+28000 | 59930000000 | 5241383550 | `627f608f24310f75f89a0865b73e31fe` | `af3086858c45c457dd7fb8695febea17` |
| title+60000 | 91930000000 | 8260192503 | `97ee16df4e2419e61334a729276e77cd` | `e75b4a7cbdcf8705ddb70eeb5c17cf5e` |
| title+88000 | 119930000000 | 11038451566 | `d3d2cc02425a974dcccec7cf6d3a63de` | `28dc312f0cd657654251fa64fd72eee1` |
| title+100000 | 131930000000 | 12226649421 | `2d19b2b5c1e0fd915e68aba26e0d8778` | `7548566822aa8b0bf3862bc728f944b4` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 31930000000 | 2732859234 | 6750 |
