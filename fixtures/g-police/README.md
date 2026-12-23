# G-Police (CD)

## Release and setup

The 1997 CD release by Psygnosis, English. The launcher says "Version
v1.18", and no patch was applied. The disc's InstallShield `SETUP`
installed it on the emulator's built-in Windows 98 SE, to the default
folder `C:\Program Files\Psygnosis\G-Police`, with a desktop shortcut.
The setup asks for no key. Its offer to install DirectX 5 was declined,
and the README it offers to show at the end was left unticked. The
install copies the program, two small files and an uninstaller, and
writes the game's paths in the registry (`C:\REGISTRY.REG`), whose
`Resource Path` sends the game to the disc (`D:\`) for its data and
films. `files.json` has the XXH3-128 of `gpolice.exe`, `gpolice.cfg`,
`lingo.dat` and `REGISTRY.REG`, and of the disc's CUE sheet and all 11
of its tracks.

- `--arg game=DIR` is that C: drive, as the setup left it, before the
  game was first started. The run puts an overlay on it.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. Track 1 is
  data, and the other 10 are audio.

## Scene: mission1

    python fixtures/run.py fixtures/g-police/mission1.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** at 3 s the plan types `gpolice` in the game's
  folder. The launcher ("G-Police Startup Options") is on the screen at
  30 s, with "16 Bit Hardware" and "D3D Device 1" chosen, and the plan
  clicks "Play G-Police". Esc at 45 s skips the opening film, Enter at
  55 s chooses New Mission, Esc at 62 s skips the mission's film, and
  Enter at 70 and 80 s goes through the briefing and the weapon load.
  From 110 s the player's gunship hovers before the hangar in mission
  1, with the city's traffic moving, to the last stop at 150 s with no
  more input.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, `pentium_ii`,
  64 MB, a Voodoo3 drawn in software (checked at every stop), the
  installed drive as C: with an overlay, and the disc as D:. 200000
  cycles, from 1998-01-01 12:00:00. The named answers are
  `video.name`, `video.voodoo.triangles`, `activity.flips` and
  `program`; each stop also saves the sound's peak.
- **What it reaches:**
  - Direct3D through execute buffers (Direct3D 1) on the Voodoo3's
    Direct3D HAL, with pre-transformed vertices
    (`XYZRHW|DIFFUSE|SPECULAR|TEX1`). As in every execute buffer, each
    triangle goes through `draw_processed` and the pipeline's `draw`.
    The emulator's log adds up to about 400 `IDirect3DDevice_Execute`
    calls a second in flight (a line such as `x398 more` stands for
    that many more calls). `video.voodoo.triangles` goes from 1,892,241
    at 110 s to 7,365,756 at 150 s: about 137,000 triangles a second, at
    about 58 flips a second.
  - In a `--trace-3d` file of a run of the same input to 125 s, the
    execute buffers set `SHADEMODE` to `GOURAUD` 62,706 times and to
    `FLAT` 60,463 times, and `TEXTUREHANDLE` about a million times:
    nearly every draw changes the texture. No Z buffer (`ZENABLE`
    false), and `ONE`/`ONE` and `SRCALPHA`/`INVSRCALPHA` blending.
  - The Voodoo3's DirectDraw page flips through `vidDesktopStartAddr`
    (#2067).
- **Limits:**
  - The input is at fixed times, with no waits. The scene is for
    comparing builds that change how the machine draws, which don't
    move the program's own timing. A change to the CPU's speed, the
    disc or the pacing of `cycles` can move the menu and the films, and
    the keys then land elsewhere.
  - The gunship doesn't move: the view in flight is the same city
    block, with traffic and lights moving.

### Results

Build: main at b469c77ba. The `cargo -v` output saved with the build
shows that cargo compiled all 23 workspace packages, with none `Fresh`,
and that it compiled `src/lib.rs` and `src/main.rs`. It doesn't show the
commit. Two runs gave the same results (`compare.py --repeat`), with the
runner at a8f70909e, which sets `RUST_DOS_VOODOO_THREADS` to `0`. A run
of #3155's head d75fa30e6, which changes how the pipeline puts the
execute buffers' triangles on the screen, gave the same results.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 3000 | 3000000005 | 3709 | `49c5cdd1ba5bc61ccb40c9bc6dbc2a0c` | `81f3dba8b6cd7199295b64aa234e5276` | 0 |
| 30000 | 30000000005 | 83549 | `66141fd3313261b08abe0cbf6daff04b` | `ccda43285df0e4b00787cb7534640a8f` | 0 |
| 45000 | 45000000000 | 2593954881 | `32115a2dfe26379db548a71b90b1cd83` | `787865d568694cb752b9016357f1b086` | 13636 |
| 55000 | 55000000005 | 2921067652 | `2f55457619412f9c356364d59c80d772` | `3487fb21c4dceaab4dce5871bc9f9827` | 7131 |
| 62000 | 62000000010 | 3953341033 | `ad2b69e8551cccc4d46bb9db77825e3c` | `e38f17b301644eef7933373bd0747fca` | 12372 |
| 70000 | 70008076335 | 4186059415 | `a255805637eeea2606c27420e67e4625` | `20919fcf0203a3a6f62bcc622db3f0c1` | 6752 |
| 80000 | 80000833520 | 4361212808 | `30602bb220023b2f618915ac74e1bc09` | `0260e5c5b2161c5f12c22fa4934089eb` | 11933 |
| 100000 | 100000000005 | 6583936477 | `94ea3aedf905e4cf4e21a8cc6a62eab9` | `6ce16a927aed969a443a6ebb7b9fdbf3` | 11428 |
| 105000 | 105000000000 | 6837603713 | `5db5bf016ab0016f3f047ebc59834a7f` | `18a3a564073c76edcd68aa2faf4fb3ba` | 10992 |
| 110000 | 110000000000 | 7836403301 | `1dceb4a1094d95b87d778f859cae2aaa` | `b333919fcd73f9d419674945e9984c4b` | 3934 |
| 115000 | 115000000000 | 8835202079 | `e41680d4ad803c0d06265f9de10cbe91` | `72b877f231239eb267704986a3454b41` | 2389 |
| 120000 | 120000000000 | 9834006403 | `920cf796856c7375280b516d371dbe02` | `2efb1d38d02730cac5334f27eaa729fc` | 2759 |
| 125000 | 125000000000 | 10832827275 | `6876106be72b95f634ed1b994f026006` | `8f934e5ae9d8ca30d4c1c9132cecd831` | 8194 |
| 130000 | 130000000000 | 11831623091 | `db22c1d86ed12d12fd7587e9e656920a` | `b8230c7c27a4697989562832d64c7179` | 9407 |
| 135000 | 135000000000 | 12830419589 | `14e6e0d267130e1ec2dea5e20c576ca1` | `27e5067a4763055c6c82377656758587` | 3859 |
| 140000 | 140000000000 | 13829220539 | `c50ac08dc6f2d7988f051235b9809ea1` | `7013e891171bff35222046c95be0e50d` | 4850 |
| 145000 | 145000000000 | 14828021613 | `cc83af58892b026a052c6d14fed82016` | `21b0205c5026da743e95d1cadc8cf098` | 4172 |
| 150000 | 150000000000 | 15826812621 | `8af825aa7c4ac69fb541ed94792c0b3b` | `89a4a97c58cf42d3e7d7c6be2394b3d6` | 6239 |

### On the ToadForce

The `toadforce` setup of `mission1.plan.json` runs the scene on the
ToadForce, drawn in software: `toadforce.conf` is `voodoo3.conf` with the
ToadForce for the Voodoo3 and a 16-bit desktop (`windows_color_depth=16`),
the Voodoo3's. Its named answers add `/api/win32/ddraw`'s `copies`. It
doesn't reach #940's change: the HAL makes no copy and writes no palette
there, and the two runs give the same results.
