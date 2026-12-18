# F1 Championship Season 2000 (2000)

## Release and setup

EA SPORTS's English CD, version 1.0 (its `Config.ini` says so),
installed with the disc's setup in the built-in Windows 98 SE, in
`C:\Program Files\EA SPORTS\F1 Championship Season 2000`. No patch
from the publisher was found, in the patches bucket or on the disc. The
XXH3-128 of the program, the configuration program `F1Config.exe`
(v1.04), the sound libraries, the `Config.ini` the setup wrote, the
BlindWrite descriptor and the image it names are in `files.json`. The
registry that the setup wrote isn't listed, since it holds the CD key.
Nothing else in the install is, so another install can give other
results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\EA SPORTS\F1 Championship Season 2000`
  and the setup's `REGISTRY.REG` in it. The install has to be one that
  F1Config hasn't run in yet, since the plan starts with its dialog.
- `--arg disc=FILE` is the BlindWrite descriptor (`.b6t`) of the CD,
  which is D:. The game needs the CD in the drive.

## Scene: quick-race

    python fixtures/run.py \
        fixtures/f1-championship-season-2000/quick-race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `F1CS2000.exe`, which starts F1Config on its first
  run. The plan waits for F1Config's dialog (`config`), clicks OK, lets
  the opening films play, and waits for the main menu (`menu`). It picks
  Quick Race 1 s after the menu, and Accept on the Team & Driver screen 12
  s after it (the car turns there, so there is no picture to wait for),
  then waits for the circuit, Australia (`circuit`), and clicks Accept 1 s
  after it. It waits for the Quick Race list (`list`) and clicks Drive 1 s
  after it, and waits for the race's 640x480 mode (`race`). The player
  starts from pole, holds still through the start lights, so the field
  goes past, holds A (the accelerator) from 14 s after `race`, and lets go
  at 35.5 s. The game steers and changes gear by itself at its default
  settings. The stops after `race` are at 2, 7, 14, 18, 24, 30 and 36 s.
- **Input:** the game reads the mouse through DirectInput, so the plan
  moves the pointer with relative moves (`dx`, `dy`), from where the
  game puts it at the main menu, and clicks where it is. Only F1Config's
  OK is clicked at a screen position.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE with an 800x600
  desktop, a Voodoo3 drawn in software (checked at every stop),
  `pentium_ii`, 128 MB, the install as C: with an overlay, and the CD as
  D:. 150000 cycles, from 2000-11-08 12:00:00. F1Config rates the
  machine Class 2 and keeps Direct3D Primary (the Voodoo3).
- **What it reaches:** Direct3D through the Voodoo3 HAL at 640x480 in 16
  bits: an `IDirect3DDevice3` (from `IDirect3D3_CreateDevice`) that draws
  transformed vertices (FVF 2C4h), which the log names by the slots it
  shares with `IDirect3DDevice2` and `IDirect3DTexture`. The field is
  ahead of the player from 14 s after `race`. The emulator's log counts
  1,933,517 `IDirect3DDevice2_DrawPrimitive` calls, 1,146
  `IDirect3DTexture_Load` and 65,065 `Surface_Lock`, against 2,724
  `Surface_Flip`, to the last stop. From `race`+14 s to `race`+36 s the
  card draws 2,061,350 triangles (`video.voodoo.triangles`), at 477 flips
  (`activity.flips`): about 4,300 a frame. In the race the log counts
  43,000 to 55,000 `DrawPrimitive` calls in each emulated second. #4512
  tracks the game's speed on the Voodoo3.
- **Limits:** the player doesn't brake or steer, and nobody takes a
  lap. The function keys and the digit keys turn the driving aids and
  details off in a race, so the plan presses neither.

### Results

Build: main at 5a8e4794. Two runs of it gave the same results on one
PC, and met all five waits at the same times. That doesn't show that
they always repeat. The hashes are XXH3-128 of the picture's dimensions
and decoded RGB pixels, as `compare.py` gives them.

| Stop (emulated ms) | Shot | Instructions | Picture | Triangles | Win32 calls |
|---|---|---:|---|---:|---:|
| 3000 | boot | 112844950 | `5779b0d9cea1800d18e5eb9f661f7492` | 0 | 23162 |
| config+500 | config | 837530472 | `dffa5d17a8df539a251197d7972dd583` | 0 | 3892945 |
| menu+1000 | menu | 10011726051 | `057343c1ced37fe961d85af9e42babb5` | 0 | 8288006 |
| menu+12000 | team | 11153404021 | `70e15094eb07c91fd1ca4247068bde4e` | 291176 | 8852104 |
| circuit+1000 | circuit | 11325658553 | `ab43d6d878f1c9ab0a046edc08a5a1af` | 327700 | 8950434 |
| list+1000 | list | 19850176420 | `c2636c0df2f31664b94d14bd0ed14241` | 328592 | 11437922 |
| race+2000 | grid | 20184709182 | `967060b6757776bda9338732654303e9` | 507044 | 11654813 |
| race+7000 | lights | 20930832500 | `40023bb37ce7a8f400ec21b06ea1b87f` | 1008284 | 12129836 |
| race+14000 | start | 21975966019 | `63f468a7a0e358424682351b0cd48bf3` | 1699648 | 12804701 |
| race+18000 | launch | 22573413687 | `f6e7c85731fbd7c7a47410d67a99cf74` | 2089333 | 13184400 |
| race+24000 | field | 23469902794 | `e6f7d79779059d260774fa587ab11b71` | 2677027 | 13740108 |
| race+30000 | chase | 24366034151 | `61b9a8368e9dfcae144343814a4a174c` | 3197136 | 14278779 |
| race+36000 | race | 25261920819 | `a72d7b8378d5e9db176fb6f17a24fdac` | 3760998 | 14847513 |

The waits, with the instructions run by then: `config` met at 7790 ms
(762,531,480), `menu` at 89060 ms (9,991,570,888), `circuit` at
102630 ms (11,304,291,892), `list` at 164800 ms (19,798,322,636) and
`race` at 166290 ms (19,886,199,830).
