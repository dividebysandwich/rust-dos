# Command & Conquer: Tiberian Sun

## Release and setup

The 1999 retail release for the USA and Asia on two CDs (GDI and Nod),
installed with its setup, version 1.08 as the menu shows it.
`files.json` gives the XXH3-128 of the installed `SUN.EXE`, `GAME.EXE`,
`GAME.ICD`, `TIBSUN.MIX`, `LANGUAGE.DLL`, `SUN.TLB` and `REGISTRY.REG`,
and of the GDI disc image's sheet and track.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `WESTWOOD\SUN` and the install's `REGISTRY.REG` in it.
  No game is saved there.
- `--arg disc=FILE` is the GDI disc's image, a CUE sheet with its track
  beside it, which is D:. The game checks for it as it starts and plays
  its films from it.

The game needs OLEAUT32's RegisterActiveObject (#3606), which main
before #3617 doesn't have: there it ends as it starts.

## Scene: skirmish

    python fixtures/run.py \
        fixtures/tiberian-sun/skirmish.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SUN.EXE` from power-on: the EVA's install film
  and the intro play to the main menu. A `wait_frame` for the menu
  (`menu`) is met at 90 s. A second after it, the plan clicks
  Multiplayer Game, and a second after the next menu shows (the wait
  `multiplayer`), Skirmish. A second after the skirmish dialog shows
  (`skirmish`), with its defaults (GDI, Grand Canyon, one AI player,
  10 units, 10000 credits), OK starts the game. At `skirmish`+20 s the
  plan drags a box over the whole battlefield, which selects every
  unit, and sends them south-west; at +32 s, north-east. The stops
  with pictures are the menu, the dialog, and every 4 s from +20 to
  +48 s, with the units on the move.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3` (checked at every stop by `video.adapter`),
  `pentium_ii`, 128 MB, the install as C: with an overlay. 200000
  cycles, from 1999-09-01 12:00:00, with `audio_peak`.
- **What it reaches:** the game's DirectDraw 16-bit picture at
  640x480, with the battlefield's terrain, its voxel vehicles and
  infantry redrawn each frame through `IDirectDrawSurface::Blt` and
  `Lock`; DirectSound; and, as it starts, OLEAUT32's
  RegisterActiveObject and the Running Object Table.
- **Waits:** the menus are pictures that stay still until a click, so
  the plan waits for them. The stops in the game come a fixed time
  after the skirmish dialog's wait: the game's load takes about 6 s of
  emulated time, and the units move from where the map starts them.

### Results

Build: fix/register-active-object (#3617) at ee8662686 (XXH3-128 of the
program `eb3f4486f37a001b40de80cf05d6423d`), with the runner at
09381f1a7. One run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1 | 1007710 | 0 | none | `f96b216fb19349e5fcd89b5ba4bade6b` | 0 |
| menu+1000 | 91000000000 | 16310448845 | `2afa70b475877d6c15cbf6d51815eda3` | `63d58999337ab9798e5d81c7b64432fe` | 17727 |
| multiplayer+1000 | 92420000000 | 16538032232 | none | `4d658e32446cfbbbdccc94b168b04de2` | 13352 |
| skirmish+1000 | 94480000000 | 16827105402 | `df62b274ed41d750ac31bba87e691c72` | `f0cc101a0acf84703e02e0b6f33461e6` | 15044 |
| skirmish+20000 | 113480000000 | 20106487331 | `ce28b8925c4855c0aa5e09d278da1f07` | `6b0a8ddb072dfbf40c1f7f19f4cab6f7` | 13976 |
| skirmish+24000 | 117480000000 | 20766543356 | `05bad328c3f2d05b46b7a008c722e7ca` | `69dd7dd6dbba77f92f5c77b8ca8ccece` | 19079 |
| skirmish+28000 | 121480000000 | 21427728839 | `6c4601405990db18097ae4f97268f8da` | `1238a431bd47525fd27f5f28776067b5` | 3336 |
| skirmish+32000 | 125480000000 | 22087943400 | `ecfe23665462a919dd10cb7a8e86c468` | `c54046a577755ee56026105c5ee2b0e4` | 3470 |
| skirmish+36000 | 129480000000 | 22748044586 | `40277bf8961ec198911b243d524834ea` | `1fb373fb5f28252f7db27a73b8d58f04` | 18294 |
| skirmish+40000 | 133480000000 | 23409714316 | `96c81091716ff4199ec43ae0d92a7fe9` | `42c938c978d89b13497f2d7d86a71327` | 4121 |
| skirmish+44000 | 137480000000 | 24073029878 | `64e1d44adea8eb73dfbbd28652ff5f28` | `dfeed1dc31c427e759446d534a99c191` | 3904 |
| skirmish+48000 | 141480006595 | 24731660087 | `4f6eb899237eff95a473ff4f21504972` | `341b851855c518e63271e1ed3d8037ee` | 4649 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 90000000000 | 16110454587 | 89990 |
| multiplayer | wait_frame | 91420000000 | 16338037469 | 310 |
| skirmish | wait_frame | 93480000000 | 16627110789 | 950 |

Main at ee37f3167 (`bc93995d863ce2bd5e1577a1df0c186b`) doesn't reach the
menu: `GAME.ICD` ends when it calls OLEAUT32's ordinal 33,
RegisterActiveObject, and the wait for the menu times out at 200 s.

## Scene: load-list

    python fixtures/run.py \
        fixtures/tiberian-sun/load-list.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SUN.EXE` from power-on, as the skirmish scene
  does. A second after the main menu shows (the wait `menu`), the plan
  clicks Load Game, and 6 s later it takes the picture of the Load
  dialog's list of saves.
- **Setup:** as the skirmish scene's. `DIR` is the install with saves
  added in `WESTWOOD\SUN`: the menu's picture differs from the one in a
  folder with no save, so the wait's hash is that of a folder with one.
  The scene is for #3642: which saves the game lists when one is cut
  short or empty.
- **What it reaches:** OLE32's StgOpenStorage, EnumElements and stream
  reads, which the dialog makes for each `SAVE*.SAV` to show its
  description and time.

### Results

Two folders, each with the install's files, and the builds of main at
83c8abc2c (XXH3-128 of the program `8fae3f49fdb754fa1506720bb2d09b29`)
and of #3712 at 051975077 (`355aee132026c6c59a16f17465caebad`), with
the runner at 649455838 and `audio_output=null` added to
`voodoo3.conf`, as the runner has no way yet to mute a run. The stops
before the Load dialog, and the wait, are the same in all four runs:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1 | 1007710 | 0 | none | `f96b216fb19349e5fcd89b5ba4bade6b` | 0 |
| menu+1000 | 91000000000 | 16310448120 | `c224045ec0a3f1c4c09b106b188158f3` | `c36da17c14fb04a5cce83204e0b875d6` | 17727 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 90000000000 | 16110453862 | 89990 |

The Load dialog at menu+7000 (97000000000 ns):

| Saves | Build | Instructions | Picture | Named answers | List |
|---|---|---|---|---|---|
| an empty version-4 docfile, 12288 bytes | main | 17428896866 | `ce0c645e9ea91b7dde3687c8feb397f6` | `7b0db11e0067f90e617bb5b1e660ca53` | empty |
| the same | #3712 | 17428896866 | `ce0c645e9ea91b7dde3687c8feb397f6` | `7b0db11e0067f90e617bb5b1e660ca53` | empty |
| a whole save, and the same cut to 200000 bytes | main | 17428902446 | `0b1c57aa18a87bb67bee3496f55098b0` | `1a1c5d9b99f4b178a98a9e88861409f1` | the whole save |
| the same | #3712 | 17428896584 | `ec2161cbaa708e3b82d69925aed0c41d` | `49d3f42665dbdd80b85b393449e8164c` | both |

The saves were made on rust-dos: the empty one as a failed save left
it before #3622, the whole one by Save Game in a mission on #3712's
build, which writes version 3.

## Scene: keyboard-options

    python fixtures/run.py \
        fixtures/tiberian-sun/keyboard-options.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SUN.EXE` from power-on, as the skirmish scene
  does. A second after the main menu shows (the wait `menu`), the plan
  clicks Options, and at +3.5 s Keyboard. The dialog opens on the
  Control category, and at +6 s the plan clicks its command Guard. At
  +7 s it clicks the "Press new shortcut key" box, at +7.5 s presses K,
  and at +8.5 s clicks Assign. At +10.5 s it clicks the box again, at
  +11 s presses Num Lock, and at +12 s presses it again, so the run
  ends with the lock as it began. The stops with pictures are the menu,
  the Keyboard dialog (+6 s), Guard picked (+7 s), K pressed (+8.5 s),
  K assigned (+9.5 s), and Num Lock pressed (+12 s and +13 s).
- **Setup:** as the skirmish scene's.
- **What it reaches:** the dialog's two `msctls_hotkey32` controls from
  the built-in COMCTL32 (#3768): the game sets the "Current shortcut"
  box with HKM_SETHOTKEY and reads the new key from the other with
  HKM_GETHOTKEY, and the controls draw the keys' names with
  GetKeyNameTextA.

### Results

Builds of main at 1e1125830 (XXH3-128 of the program
`754c184c55d4ade4f42e09637936f889`) and of #3773 at 80b74c73f
(`877b50f39490dae68519eb1940b3ae8e`), with the runner at 80b74c73f.
The stops to +7.5 s have the same pictures in both runs; the wait for
the menu is met at 90 s in both. From the keys on:

| Stop (ms) | Main's picture | #3773's picture | What #3773 shows |
|---|---|---|---|
| menu+8500 | `51a3a182c65d352eeb7db3df9b124eee` | `fd5f378409bbafd8c8d7d4ffd7d6fe87` | "K" in the new key's box, "G" as Guard's current shortcut |
| menu+9500 | `033230f9d8b8802233bf1560ae2ba31f` | `82513411450a1d45dab61da9ba11c9cf` | "K" as the current shortcut |
| menu+12000 | `48239410c177848e39cb70b6dce6c867` | `37e5a9556fa7e64b10c8f92e9e652e26` | "Num Lock" in the new key's box |
| menu+13000 | `48239410c177848e39cb70b6dce6c867` | `37e5a9556fa7e64b10c8f92e9e652e26` | the same |

On main both boxes stay empty at every stop, and Assign changes nothing.
