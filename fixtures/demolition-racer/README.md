# Demolition Racer (1999)

## Release and setup

Demolition Racer (Pitbull Syndicate / Infogrames), the European CD (En,
Fr, De, Es, It), installed with the disc's own setup on the built-in
Windows 98 SE (Typical, no DirectX 7.0a). The game's exact version is
unknown, and no patch is applied. The setup of the Windows Media Audio
runtime that the game installs failed on the built-in Windows (#2148),
so its files (`wmaudsdk.dll`, `msaud32.acm`, `DRMClien.dll`,
`asfsipc.dll`, `DrmStor.dll`, `strmdll.dll`) were put in
`WINDOWS\SYSTEM` by hand and its ACM driver's key added to the install's
`REGISTRY.REG`. In the game's properties dialog, 800x600 and fog were
chosen, and the install has one player profile (`players\player00.sav`).

The XXH3-128 of the program, of the film library `binkw32.dll`, of the
player profile, of the runtime's files, of `REGISTRY.REG` and of the
disc image are in `files.json`. Nothing else in the install is, so
another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Infogrames\Demolition Racer`, the
  runtime's files in `WINDOWS\SYSTEM` and `REGISTRY.REG` in it.
- `--arg disc=FILE` is the game's CUE sheet, with its BIN beside it,
  which is D:.

## Scene: race-a68d9c59

    python fixtures/run.py fixtures/demolition-racer/race-a68d9c59.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DR.EXE` from power-on. Enter at the properties
  dialog at 20 s, Escape at 40, 60 and 66 s through the three films,
  then Enter at 75, 80, 85, 90, 97, 102 and 108 s through Single Race,
  the name, Select Game, Select Circuit and Select Car to the race,
  which is on screen from 135 s. The last stop is at 150 s. The name
  ends in the commit the plan was made on, the first main whose menus
  needed the Enter at 108 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_ii`, 128 MB. 60000
  cycles, from 1999-11-01 12:00:00. `toadforce.conf` (`--setup
  toadforce`) is the same with a ToadForce in its place, drawn in
  software (checked at every stop). There the game sets its world, view
  and projection matrices through `IDirect3DDevice7`.
- **What it reaches:** the Bink films, the menus at 640x480 and the race
  at 800x600 on the Voodoo3, with rain. `video.voodoo.triangles` counts
  372,336 triangles by 120 s and 4,164,632 by 150 s.
- **Limits:** the input is at fixed times, with no waits. No key is held
  in the race, so the car stands at the start.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000016 | 10104349 | none | `59e77b2d364396559500942d21d91e39` | 0 |
| 40000 | 40000000000 | 1189044596 | none | `625b2ca2d02af7c8ab7cf1960d3d678e` | 24623 |
| 60000 | 60000000000 | 2370256450 | none | `df86214d4cf5cb09ce34b1dd3aa0af9e` | 20970 |
| 66000 | 66000000000 | 2727643993 | none | `76bfc9e875154cca1b5c28d08da1170b` | 9509 |
| 75000 | 75000000000 | 3263668964 | none | `1fffb42ea196a2bfe1ea3b4e3910d55a` | 0 |
| 80000 | 80000000016 | 3388023748 | none | `b4b56ef6b41fc131a5de43e05a7dc58c` | 12838 |
| 85000 | 85000000016 | 3539703713 | none | `c7f8af9024a00146ae1081959e2d5b84` | 14740 |
| 90000 | 90000000016 | 3696463628 | none | `8d674394ad240de28f122537804777dd` | 14323 |
| 97000 | 97000000016 | 3899192108 | `539837b2fd0b128220fd43f719799724` | `f939d0419384d1ddbae25f24cbe2f83c` | 15459 |
| 102000 | 102000000016 | 4079248399 | none | `42e75314e3e59640a6b5349629c002d7` | 16275 |
| 103000 | 103000000000 | 4103863464 | `4fb791e12678958fc73ba13bf2954035` | `783f4ed94c616af24aa1dca1e20e945a` | 15073 |
| 108000 | 108000000000 | 4211941323 | none | `b2a2b165de7d613cfe4d925a9ba71469` | 15633 |
| 109000 | 109000000016 | 4232550441 | `d9a855e88ab143756602e91446d35132` | `908e130897d683f8569abdf4ca3ffce1` | 15640 |
| 120000 | 120000000000 | 4871168741 | `9b6e33b42f2db8b3e96f36f893499ba5` | `c8364f58e7b0814435adb6995b05e179` | 15214 |
| 135000 | 135000000016 | 5713038343 | `fa12c26d07c8845136f144d39b94ac96` | `4b0c77eecc2375d5c904cabbfacf26b9` | 32768 |
| 150000 | 150000000016 | 6332699042 | `189231f859cb1cc8e000e91751f1f389` | `f09bb057c26513f5b184b97d72a13244` | 27082 |

## Scene: race

    python fixtures/run.py \
        fixtures/demolition-racer/race.plan.json \
        --setup opengl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DR.exe`, from power-on to the first seconds of a
  single race. The game opens its properties dialog first: a wait for
  the program's code just before it (the code after its call of
  `ShowCursor`, at 0040B068) and Enter 2 s later close it. Then three
  films play from the CD (Infogrames, Pitbull Syndicate, the intro):
  Esc at 28 s skips the second and Esc at 40 s the third, and Esc at
  46 s leaves the legal screen. A wait for the main menu's first frame
  (the code after its keyboard read, at 0040A679) times the menus:
  Enter 5, 10, 15, 22, 27 and 33 s after it picks Single Race, the
  player's name, the game, the circuit (USS Demolition), the car, and
  Race in the car's menu. A wait for the race's first drawing (the code
  after its first `DrawIndexedPrimitiveVB`, at 00402837) times the
  race's pictures, 2, 7, 15 and 25 s after it, with no input: the
  start lights, then the other cars driving off.
- **Setup:** `opengl.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  with OpenGL, `pentium_ii`, 128 MB, the install as C: with an overlay,
  and the disc as D:. 60000 cycles, from 1999-11-01 12:00:00. The
  renderer is checked, and the Voodoo's counters saved, at every stop.
- **What it reaches:** Direct3D 7 on the Voodoo3: the menus' 3D
  backgrounds and car, the loading screen and the race at 800x600.
- **Limits:** with `--deterministic`, OpenGL draws what the card
  records (`video.voodoo.opengl` is true at every stop), but the card
  has no link to the GPU: it reads its buffers from its own memory,
  which its own rasteriser draws, and the pictures come from that
  memory. So the GPU's read-back counters in the answers
  (`gpu_read_backs`, `gpu_partial_reads`, `gpu_read_rows`) stay 0
  here: they need a live run at the same settings. The films' Esc and
  the legal screen's Esc are at fixed times: a film takes Esc whenever
  it plays, and the legal screen shows right after the third film ends,
  so they land in the same place unless a build is several seconds
  faster or slower there. The waits are on the game's code, so a build
  where the game takes another path doesn't meet them, and the run ends
  as incomplete. A `wait_address` that stays queued changes how this
  game runs (#3327), so the films' Esc keys aren't sent after waits,
  and moving or adding a wait changes the results.

### Results

One run on main dd5c8f0d1 (XXH3-128 of the program
`9295dace5eef22b10a44e2beec40e522`), from power-on. The named answers'
hash covers the `/api/status` values that the plan names. The Voodoo
has drawn 18908 triangles at the main menu and 4196795 at the last
stop, with 3598 flips there. The first stop, at 1 ms, takes no
picture.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1007700 | 0 | none | `f313c7c47aec46a21e1b293625bb5517` |
| properties+2000 | 2180000016 | 10063184 | `51e5bfa5ba75bf029097004949fd4437` | `f313c7c47aec46a21e1b293625bb5517` |
| 10000 | 10000000000 | 472134781 | `09fac8d2f618956d4b0b7fbe3b76b264` | `fcfb840545d9f1b4dcf7e6afb4c6d953` |
| 28000 | 28000000000 | 1533027149 | `52663e00f33aece2355e75d40dd5413e` | `e873da4773c26d99090a9b69949b9910` |
| 40000 | 40000000000 | 2243008071 | `293f1c224591299a6288403199ef75b7` | `6e7a57699fd4504b0a27c882e18f356c` |
| 46000 | 46000000000 | 2598855405 | `d6dee15fc86cfa75ea29e409556a6bb8` | `cc4e6943000b29e979b1d6bf73498bd4` |
| menu+5000 | 57700000000 | 3208953798 | `31074417c3d393d789b640e04e5e6441` | `417858cbe5f7b5427a7e04d14508bae5` |
| menu+10000 | 62700000000 | 3355748795 | `9bd5c564c4d451494ddf1cfe9fc195ea` | `fc0614f5daad58c5c65d51734b718b49` |
| menu+15000 | 67700000016 | 3516473076 | `baeb1b7ad41ac81368556fdd2d7de6cc` | `47b33819a1f651718f8383eddf5b3812` |
| menu+22000 | 74700000016 | 3721909259 | `888bc743774abd4dbbbbbb8185ed857d` | `ed845ea637f134f2dc8fa48889cf3012` |
| menu+27000 | 79700000016 | 3905097096 | `f4f801e8e1c5eaf269c8e64d421b10ea` | `66008a9cbb7f2179b6adfd105014ce3c` |
| menu+33000 | 85700000016 | 4036652496 | `e7fba0b8df985449b97d6a9a4e8f6cdc` | `ce373a38ddca1ca12fc4daf9965ad03d` |
| race+2000 | 105210000000 | 5145515880 | `23c02fe0225f5516591039c93e00bb8c` | `eed322e65678e2e1c273028f5ee273b4` |
| race+7000 | 110210000000 | 5423123381 | `9858f05a3d8a1f31c1ebc8716b6611b5` | `0f2a649e86b217dcf34015820f3b58f2` |
| race+15000 | 118210000000 | 5768939253 | `0336c461fafd875d51add50412df21c4` | `980ae9db7f08ce40dadca2de67d2ac36` |
| race+25000 | 128210000000 | 6177196513 | `80905636e8dcf5227618d803616a9e79` | `28c85a70e305314f692353c65e4a73f7` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| properties | wait_address | 180000016 | 10058572 | 170 |
| menu | wait_address | 52700000000 | 2998151846 | 6620 |
| race | wait_address | 103210000000 | 5026787635 | 17429 |
