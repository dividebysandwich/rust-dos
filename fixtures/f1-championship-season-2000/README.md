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

- **What it runs:** `F1CS2000.exe`, which starts F1Config on its first run.
  The plan waits until F1Config has shown its dialog (`config`, the return
  of `ShowWindow`; the picture has the processor's speed as the program
  measures it, which a small change in timing moves by 1 MHz), clicks OK,
  lets the opening films play, and waits for the main menu (`menu`). It
  picks Quick Race 1 s after the menu and waits for the Team & Driver screen
  with the busy cursor, before the car is drawn (`loading`). The car takes
  about 1.3 s to load and then turns, so no later picture stays on screen to
  wait for: the plan clicks Accept 3 s after `loading`. It waits for the
  circuit, Australia (`circuit`), and clicks Accept 1 s after it. It waits
  for the Quick Race list (`list`) and clicks Drive 1 s after it, and waits
  for the race's 640x480 mode (`race`). The player starts from pole, holds
  still through the start lights, so the field goes past, holds A (the
  accelerator) from 14 s after `race`, and lets go at 35.5 s. The game
  steers and changes gear by itself at its default settings. The stops after
  `race` are at 2, 7, 14, 18, 24, 30 and 36 s.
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
  ahead of the player from 14 s after `race`. On main at 5a8e4794 the log
  counts 1,841,060 `IDirect3DDevice2_DrawPrimitive` calls, 1,098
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

Build: main at 0dd64c1e0, one run from power-on without the state cache.
The hashes are XXH3-128 of the picture's dimensions and decoded RGB
pixels, as `compare.py` gives them.

F1Config's dialog asks for Tahoma. Builds before #5194 drew it in System,
larger and with OK in another place, and stop at the wait `menu`. It is
still taller than on Windows 98 SE (#5381).

| Stop (emulated ms) | Shot | Instructions | Picture | Triangles | Win32 calls |
|---|---|---:|---|---:|---:|
| 3000 | boot | 112814581 | `9a80a06079acf237c2829781fb8abe2f` | 0 | 23159 |
| config+500 | config | 837499774 | `6d70ac70f7cb7117f316f318c36f82f0` | 0 | 3891338 |
| menu+1000 | menu | 10011629701 | `057343c1ced37fe961d85af9e42babb5` | 0 | 8286500 |
| loading+3000 | team | 10486704941 | `b30fe94d8c0fbbd873516a7d14a31ff4` | 67372 | 8458208 |
| circuit+1000 | circuit | 10646165196 | `7bf536dda00de56558deeb782cd131b2` | 99893 | 8548718 |
| list+1000 | list | 19155835164 | `7be47c7639fe0f36da22d5f6b943e238` | 100769 | 11035138 |
| race+2000 | grid | 19489650730 | `8ddbcd4044a5019148624968afb31d2d` | 279229 | 11251557 |
| race+7000 | lights | 20235799610 | `b06f44686a8e0297858ecf02895e9748` | 776757 | 11721694 |
| race+14000 | start | 21280505565 | `7946f9f64bb4d0f817a1f7c084718503` | 1480236 | 12402330 |
| race+18000 | launch | 21877981923 | `8377ae69f4caf4097c92a12a071033cd` | 1869684 | 12785889 |
| race+24000 | field | 22774458235 | `0be54126dd2788930c20fbb1e25a6a8f` | 2451130 | 13340310 |
| race+30000 | chase | 23670852664 | `84dc9f0e45f9295edf56984b9ad5fbf9` | 2940021 | 13851848 |
| race+36000 | race | 24566794387 | `da65d255f3909f65a09c8f3df70d4f79` | 3487911 | 14403539 |

The waits, with the instructions run by then: `config` met at 7790 ms
(762,500,782), `menu` at 89090 ms (9,991,421,096), `loading` at
92540 ms (10,101,293,706), `circuit` at 97090 ms (10,624,613,157),
`list` at 159350 ms (19,104,045,073) and `race` at 160830 ms
(19,191,871,869).
