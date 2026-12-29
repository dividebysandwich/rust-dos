# MechWarrior 4: Vengeance

## Release and setup

USA 2-disc retail release of MechWarrior 4: Vengeance (2000, Microsoft /
FASA Interactive; `mw4.exe`, `MW4.ICD`, and `autoconfig.exe` `FileVersion`
`01.06.11.0220`, `EBUEula.dll` `1, 2000, 6, 801`, `blade.dll` and
`Language.dll` `1`). No official patch was found on Disc 1, on Disc 2, or
in the patches bucket (`prefix "Mech"` returned empty).

Installed with Disc 1's `SETUP.EXE` (swapping to Disc 2 during
installation) under built-in Windows 98 SE (#4668, so `SETUP.EXE`
registers all four bundled TrueType fonts: `ABAEXBC.TTF`, `ARLRDBD.TTF`,
`MICROSBE.TTF`, and `VERDREF.ttf` in `REGISTRY.REG`). `GameOS.vxd` and
`binkw32.dll` are not standalone files in the installed folder
(`GameOS.vxd` is embedded in `MW4.ICD`, and movies use DirectShow).

- `--arg game=DIR` is the C: drive folder containing the installed game
  and `REGISTRY.REG` as left by the setup (no created pilot profiles).
- `--arg disc=FILE` is Disc 1's cue sheet
  (`MechWarrior 4 - Vengeance (USA) (Disc 1).cue`), mounted read-only as
  D:.

`files.json` lists the XXH3-128 hashes of `REGISTRY.REG`, `mw4.exe`,
`MW4.ICD`, `autoconfig.exe`, `blade.dll`, `EBUEula.dll`, `clokspl.exe`,
`clcd16.dll`, `clcd32.dll`, `dplayerx.dll`, `drvmgt.dll`, `Language.dll`,
`MissionLang.dll`, `ScriptStrings.dll`, the four installed TTFs, the Disc
1 cue sheet, and the raw Disc 1 `.bin` track image.

## Scene: roster

    python fixtures/run.py \
        fixtures/mechwarrior-4-vengeance/roster.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MW4.EXE` from power-on under built-in Windows 98 SE
  (`svga_voodoo3`, `pentium_ii`, 128 MB, `windows_resolution=800x600`,
  150000 cycles, start time `2000-11-22 12:00:00`, `click_settle_ms: 50`).
- **Inputs:** waits at 1 s for `wait_frame` `config-util` (`timeout_ms`:
  35000), clicks **Continue** at (540, 295) 200 ms later and waits for
  `eula` (`timeout_ms`: 10000), clicks **Accept** at (245, 495) 200 ms
  later, captures the intro FMV at `eula+10000` and presses Escape
  (`hold_ms: 100`), captures **CREATE PILOT PROFILE** at `eula+16000` and
  clicks **CANCEL** at (540, 410), and captures the **Roster** screen at
  `eula+18000`. No `wait_frame` is placed on `create-pilot` because the
  screen has a blinking text caret and an animated 3D background behind
  the dialog.
- **What it shows:** `MW4.ICD` and `GameOS.vxd` clearing the three GameOS
  startup blockers (#4355, fixed in #4661): `MSVCRT.isleadbyte`, VMM
  `Out_Debug_String` (`0001_00C2h`, logging
  `[VMM] Out_Debug_String: In GetVersion!!!`), and `CR4.PCE` (bit 8)
  preserved across real-mode and `v86mon` transitions. On pre-#4661
  `main` (`d6bc4bae3`), `MW4.ICD` exits before the Configuration Utility
  dialog (`ExitProcess(0xFF)`). On `origin/main` (`fa02a7e75`) with the
  registered TTFs (#4668), the scene runs through the opening FMV and
  into the 3D-backed Roster screen (957 flips and 175,100 triangles drawn
  by the Voodoo3 software renderer at `eula+18000`).
- **Limits:** covers startup through the Roster screen on `svga_voodoo3`
  in software mode only; does not enter a mission, exercise
  `svga_toadforce`, or re-run `SETUP.EXE` (where `MICROSBE.TTF` glyph
  distortion is tracked in #4667).

### Results

Build: main at 0dd64c1e0. Two runs from power-on without the state cache
gave the same results.

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `boot` | 1000000010 | 40472993 | `c6ab673aee755652467791f030873ae3` | 0 | 0 |
| `config-util` | 11750000003 | 1288618446 | `e18fbd918561e7f1e9b6882c53f5421a` | 0 | 0 |
| `eula` | 12200000010 | 1325701812 | `91eea58bfa5200af32813d0890ac7288` | 0 | 0 |
| `intro-fmv` | 22000000010 | 1455619243 | `0b71b22dc902f38c10487b2c8d7a688a` | 549 | 2198 |
| `create-pilot` | 28000000003 | 1755099809 | `1ef1dfea621858fe46439458ee6bb766` | 837 | 145534 |
| `roster` | 30006045943 | 1804259719 | `026da1208da4433de5cdb6b4b1ff41f6` | 957 | 174872 |

Two changes of the built-in Windows show in the pictures that are waited
for, and builds before them stop at these waits:

- Reset Defaults in the configuration dialog, which has the focus, has the
  border of a default button (#5177), as on Windows 98 SE, also when the
  dialog hides the lists before it (`fixtures/probe-dialog-default-button`).
- The license is in "Times", which gives Times New Roman (#5194), and
  wraps where Windows 98 SE wraps it (`wrap.c` in
  `fixtures/probe-rich-edit`).

| Wait | `wait_frame` hash | Met at (ns) | Instructions | Waited (ms) | Timeout (ms) |
|---|---|---|---|---|---|
| `config-util` | `574018116400671011512ef4` | 11550000003 | 1258618782 | 10539 | 35000 |
| `eula` | `412412eb0cbf194ded982c77` | 12000000010 | 1325693108 | 140 | 10000 |

On main before #4661 (d6bc4bae3) the scene stops at `config-util`: the
log has `MW4.ICD needs MSVCRT.DLL's function isleadbyte (called from
0041E030)` and `KERNEL32.ExitProcess(000000FF)`.

## Scene: fight

    python fixtures/run.py \
        fixtures/mechwarrior-4-vengeance/fight-voodoo3.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

`fight-toadforce.plan.json` is the same scene for the two ToadForce
setups. The machine, the cycles and the start time are the roster
scene's.

- **What it runs:** from power-on through the configuration dialog, the
  license and the intro film to a pilot named A. Then Instant Action,
  Mission Play: Operation 1, Mission 1, in an Argus. The mission's film
  is over by `cockpit`. From `quiet` the 'Mech walks at full speed, and
  by `arrive` it is at the enemies. It takes its next target and fires
  until `fight-2`.
- **Setups:** `voodoo3` and `toadforce` draw in software, the same on
  every host. `voodoo3-opengl` and `toadforce-opengl` draw on the host's
  GPU, as in play, and are the ones to profile. The pictures waited for
  are 2D ones, the same on both renderers.
- **What it reaches:** a fight at 800x600 through Direct3D 7, with
  tanks, buildings and lasers. The game reads a byte of every second
  frame, to wait for the card, which on a Voodoo3 with OpenGL reads the
  frame back from the GPU.
- **Limits:** one mission's first minute, in one 'Mech. Nothing is waited
  for after the license: the screens from there on move, so the input
  comes at fixed times from it.

### Results

Build: main at 0dd64c1e0. Two runs of each setup, from power-on without the
state cache, gave the same results.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `config-util` | 11750000003 | 1288618446 | `e18fbd918561e7f1e9b6882c53f5421a` | 0 | 0 |
| `create-pilot` | 28000000003 | 1755099809 | `1ef1dfea621858fe46439458ee6bb766` | 837 | 145534 |
| `roster` | 32611306563 | 1892476985 | `4ebe6f029263ea27c47a0aaf63f8fa20` | 1105 | 228226 |
| `menu` | 36200000003 | 2252433849 | `cacbe41eeb0890f9f126512e9e6fffca` | 1280 | 386572 |
| `instant-action` | 40000000010 | 2528153328 | `bd407a804789c3b79e79bf9df5649d38` | 1440 | 549144 |
| `cockpit` | 98000000003 | 11136438807 | `5cb921c5221f9f363ff6ff85fca7e4f2` | 2971 | 4170327 |
| `quiet` | 108000000003 | 12626958970 | `2d4747f3a1b16c864e83beae5da7a8eb` | 3139 | 5089994 |
| `arrive` | 128000000003 | 15605618781 | `fb4e7134d74678efb6b864fb5d9ca349` | 3445 | 6877075 |
| `fight-1` | 143000000003 | 17842036771 | `f9698dc4f71815dfbfde979d47f1ffd8` | 3655 | 8156584 |
| `fight-2` | 158000000003 | 20081349811 | `80b8da212c8faa2f34f8dddeeed25aa4` | 3855 | 9372312 |
| `end` | 159000000003 | 20230686787 | `158e4000f8591fc379f1d820fb12dafd` | 3866 | 9435463 |

`toadforce`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Primitives |
|---|---|---|---|---|---|
| `config-util` | 11710000003 | 1285687755 | `fd4153ee19a31ab933765039c41431ae` | 0 | 0 |
| `create-pilot` | 27980000003 | 1754894151 | `278f1cca917875251f1181673a64856d` | 835 | 131052 |
| `roster` | 32588438343 | 1891854193 | `71291a5bc3306a925b68658a5917084c` | 1102 | 202814 |
| `menu` | 36180000010 | 2251543614 | `a7bf9c08da569fed5be3de113f3ede11` | 1276 | 323770 |
| `instant-action` | 39980000010 | 2526292093 | `1b2dba52c3dd8f21502893b641f84e95` | 1435 | 477300 |
| `cockpit` | 97980000003 | 11134825720 | `b8f18f490204c1a8f124ef153b3686d7` | 2962 | 4091277 |
| `quiet` | 107980000003 | 12625057264 | `9af83444afc7637fb609e70a0f9991aa` | 3132 | 5003362 |
| `arrive` | 127980000003 | 15603591545 | `4b0ff8764715269aebae10aa9724b163` | 3461 | 6775718 |
| `fight-1` | 142980000003 | 17840681756 | `12508f1eeb73e4b64cac5fb6010d323f` | 3687 | 8107026 |
| `fight-2` | 157980000003 | 20078868886 | `e540c19c35d4521297c589b37b1259f4` | 3900 | 9409614 |
| `end` | 158980000003 | 20228293064 | `46e1d532c05c6567893e520eb847291d` | 3911 | 9494971 |

`voodoo3-opengl`, on a GeForce RTX 4080. Its pictures are the GPU's, so
no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs |
|---|---|---|---|---|---|---|
| `config-util` | 11750000003 | 1288618446 | 0 | 0 | 0 | 0 |
| `create-pilot` | 28000000003 | 1755099809 | 837 | 145534 | 0 | 0 |
| `roster` | 32611306563 | 1892476985 | 1105 | 228226 | 0 | 0 |
| `menu` | 36200000003 | 2252433849 | 1280 | 386572 | 0 | 0 |
| `instant-action` | 40000000010 | 2528153328 | 1440 | 549144 | 0 | 0 |
| `cockpit` | 98000000003 | 11136438807 | 2971 | 4170327 | 3617319 | 762 |
| `quiet` | 108000000003 | 12626958970 | 3139 | 5089994 | 4537324 | 846 |
| `arrive` | 128000000003 | 15605618781 | 3445 | 6877075 | 6325017 | 999 |
| `fight-1` | 143000000003 | 17842036771 | 3655 | 8156584 | 7604946 | 1104 |
| `fight-2` | 158000000003 | 20081349811 | 3855 | 9372312 | 8821074 | 1204 |
| `end` | 159000000003 | 20230686787 | 3866 | 9435463 | 8884247 | 1209 |

`toadforce-opengl`, on the same card:

| Stop | Emulated time (ns) | Instructions | Flips | Primitives |
|---|---|---|---|---|
| `config-util` | 11710000003 | 1285687755 | 0 | 0 |
| `create-pilot` | 27980000003 | 1754894151 | 835 | 131052 |
| `roster` | 32588438343 | 1891854193 | 1102 | 202814 |
| `menu` | 36180000010 | 2251543614 | 1276 | 323770 |
| `instant-action` | 39980000010 | 2526292093 | 1435 | 477300 |
| `cockpit` | 97980000003 | 11134825720 | 2962 | 4091277 |
| `quiet` | 107980000003 | 12625057264 | 3132 | 5003362 |
| `arrive` | 127980000003 | 15603591545 | 3461 | 6775718 |
| `fight-1` | 142980000003 | 17840681756 | 3687 | 8107026 |
| `fight-2` | 157980000003 | 20078868886 | 3900 | 9409614 |
| `end` | 158980000003 | 20228293064 | 3911 | 9494971 |
