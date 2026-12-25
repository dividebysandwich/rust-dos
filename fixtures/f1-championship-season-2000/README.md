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
  Quick Race 1 s after the menu and waits for the Team & Driver screen
  with the busy cursor, before the car is drawn (`loading`). The car takes
  about 1.3 s to load and then turns, so no later picture stays on screen
  to wait for: the plan clicks Accept 3 s after `loading`. It waits for
  the circuit, Australia (`circuit`), and clicks Accept 1 s after it. It
  waits for the Quick Race list (`list`) and clicks Drive 1 s after it,
  and waits for the race's 640x480 mode (`race`). The player starts from
  pole, holds still through the start lights, so the field goes past,
  holds A (the accelerator) from 14 s after `race`, and lets go at 35.5 s.
  The game steers and changes gear by itself at its default settings. The
  stops after `race` are at 2, 7, 14, 18, 24, 30 and 36 s.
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
  1,841,060 `IDirect3DDevice2_DrawPrimitive` calls, 1,098
  `IDirect3DTexture_Load` and 62,980 `Surface_Lock`, against 2,642
  `Surface_Flip`, to the last stop. From `race`+14 s to `race`+36 s the
  card draws 2,083,952 triangles (`video.voodoo.triangles`), at 461 flips
  (`activity.flips`): about 4,500 a frame. In the race the log counts
  43,000 to 55,000 `DrawPrimitive` calls in each emulated second. #4512
  tracks the game's speed on the Voodoo3.
- **Limits:** the player doesn't brake or steer, and nobody takes a
  lap. The function keys and the digit keys turn the driving aids and
  details off in a race, so the plan presses neither.

### Results

The plan's `config` is main's frame at 0dd64c1e0. F1Config's dialog asks
for Tahoma. Builds before #5194 drew it in System, larger and with OK in
another place. It is still taller than on Windows 98 SE (#5381). The
tables are an older build's:

Build: main at 5a8e4794. Two runs of it gave the same results on one
PC, and met all six waits at the same times. That doesn't show that
they always repeat. The hashes are XXH3-128 of the picture's dimensions
and decoded RGB pixels, as `compare.py` gives them.

| Stop (emulated ms) | Shot | Instructions | Picture | Triangles | Win32 calls |
|---|---|---:|---|---:|---:|
| 3000 | boot | 112844950 | `5779b0d9cea1800d18e5eb9f661f7492` | 0 | 23162 |
| config+500 | config | 837530472 | `dffa5d17a8df539a251197d7972dd583` | 0 | 3892945 |
| menu+1000 | menu | 10011726051 | `057343c1ced37fe961d85af9e42babb5` | 0 | 8288006 |
| loading+3000 | team | 10489207519 | `3f4b13c93af9f970fb0b33aabe930019` | 67295 | 8459336 |
| circuit+1000 | circuit | 10661147846 | `ab43d6d878f1c9ab0a046edc08a5a1af` | 105146 | 8559282 |
| list+1000 | list | 19152890759 | `c2636c0df2f31664b94d14bd0ed14241` | 106038 | 11046851 |
| race+2000 | grid | 19486736550 | `28fd55e8467350f868de880382efec10` | 284490 | 11263317 |
| race+7000 | lights | 20232859261 | `641dceb9a006570f84c7b58470c48657` | 785732 | 11738062 |
| race+14000 | start | 21277519931 | `414e675ae924726128dfed8a479857a5` | 1494822 | 12422503 |
| race+18000 | launch | 21875030688 | `fb4ef6c8ac17ff062d72cd3926fd9882` | 1887600 | 12804455 |
| race+24000 | field | 22771425224 | `23993b7037039b28a55350d7798973b2` | 2483041 | 13379092 |
| race+30000 | chase | 23667838307 | `de47be4e060010fc189b6640d2ac27f5` | 3014379 | 13915313 |
| race+36000 | race | 24563941882 | `991685882c86bd219443a46c6e520f21` | 3578774 | 14476846 |

The waits, with the instructions run by then: `config` met at 7790 ms
(762,531,480), `menu` at 89060 ms (9,991,570,888), `loading` at
92500 ms (10,100,192,251), `circuit` at 97060 ms (10,639,837,265),
`list` at 159050 ms (19,101,422,519) and `race` at 160530 ms
(19,188,803,335).
