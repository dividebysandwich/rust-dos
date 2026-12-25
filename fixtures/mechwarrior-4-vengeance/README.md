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

Build: main at b80ed71ac. One run from power-on, without the state cache.

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `boot` | 1000000010 | 40462773 | `a2ecb7ac6c99b02b8c42b8e4dfee3142` | 0 | 0 |
| `config-util` | 11720000003 | 1283107550 | `bde81998e3fe42343ce1615b311ceec9` | 0 | 0 |
| `eula` | 12190000010 | 1323302419 | `d923f4aa1018c9028aeb07d34edce80f` | 0 | 0 |
| `intro-fmv` | 21998143603 | 1453275214 | `0b71b22dc902f38c10487b2c8d7a688a` | 550 | 2198 |
| `create-pilot` | 27993159563 | 1752098277 | `d25d1e5a8a2c6a28e38b7988dd6383b6` | 838 | 145986 |
| `roster` | 29990000003 | 1801420764 | `37812c019a81ea256bc37880fba23249` | 958 | 175298 |

The hashes of the waits are the plan's, from main at 8425db521, which draws
the license in the font and color its file asks for. The times are the
older build's.

| Wait | `wait_frame` hash | Met at (ns) | Instructions | Waited (ms) | Timeout (ms) |
|---|---|---|---|---|---|
| `config-util` | `1e34352a47366657abd3d020` | 11520000003 | 1253107998 | 10509 | 35000 |
| `eula` | `1dcd4dc72424de81cfe16eb9` | 11990000010 | 1323293732 | 160 | 10000 |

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

Build: main at b80ed71ac. One run of each setup, from power-on without the
state cache.

`voodoo3`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Triangles |
|---|---|---|---|---|---|
| `config-util` | 11720000003 | 1283107550 | `bde81998e3fe42343ce1615b311ceec9` | 0 | 0 |
| `create-pilot` | 27993159563 | 1752098277 | `d25d1e5a8a2c6a28e38b7988dd6383b6` | 838 | 145986 |
| `roster` | 32590000003 | 1889363501 | `4803a042a843c774c0ce00f697e6eca5` | 1105 | 228592 |
| `menu` | 36190000010 | 2249568296 | `35c8fdbb8466bdd6b607360bbfdd67a2` | 1280 | 387208 |
| `instant-action` | 39990000003 | 2524896624 | `bd407a804789c3b79e79bf9df5649d38` | 1441 | 549390 |
| `cockpit` | 97990000003 | 11133830058 | `cdbd05440da769a6c5aed17e33cebafa` | 2972 | 4172551 |
| `quiet` | 107990000003 | 12624095349 | `2d8d4f6161d0f7e2fc822c1650aeb269` | 3141 | 5095032 |
| `arrive` | 127990000003 | 15600432553 | `ba13c50fc1a8fc6e2297470ab85b4ff9` | 3476 | 6919705 |
| `fight-1` | 142990000003 | 17838200502 | `f6a656877324fd7755660f33c38e2f0f` | 3692 | 8079016 |
| `fight-2` | 157990000003 | 20077543869 | `e7b7c68cdf551e203479c99b6bc3210f` | 3888 | 9236739 |
| `end` | 158990000003 | 20226790809 | `a196a28cd1d78423c292a1e2521a5d4d` | 3903 | 9312248 |

`toadforce`:

| Stop | Emulated time (ns) | Instructions | Picture | Flips | Primitives |
|---|---|---|---|---|---|
| `config-util` | 11700000003 | 1283102308 | `a4f5e15cffe9a352b83def2c41c38e26` | 0 | 0 |
| `create-pilot` | 27980379383 | 1752021818 | `ec73f6f08dc4528a5d46fd717afd0460` | 835 | 130164 |
| `roster` | 32576405510 | 1889177693 | `88884d0788f32dbd045f766c209f4b31` | 1102 | 202168 |
| `menu` | 36170000003 | 2246889848 | `7ab31a5cb587751b74d73b27a7be1bfd` | 1276 | 321932 |
| `instant-action` | 39970000003 | 2521615248 | `1b2dba52c3dd8f21502893b641f84e95` | 1435 | 475462 |
| `cockpit` | 97970000003 | 11130483519 | `d2957c762b9a7b03f5470fbe010df115` | 2965 | 4094964 |
| `quiet` | 107970000003 | 12620946262 | `0e80ecbb16f22ab987cb0373275b8834` | 3133 | 5005552 |
| `arrive` | 127970000003 | 15597463177 | `f0d4c741a03b5bbc3d064aa99ccd0ede` | 3459 | 6740748 |
| `fight-1` | 142970000003 | 17833356313 | `51f606514d12ddfa744272fedc479be3` | 3728 | 7830285 |
| `fight-2` | 157970000003 | 20068716941 | `56d4adb10e5d04cca7ed454c81b97f8d` | 4050 | 8825963 |
| `end` | 158970000003 | 20217806908 | `d6f5de2ee04b99154d337bfd3a2ebdd0` | 4073 | 8899684 |

`voodoo3-opengl`, on a GeForce RTX 4080. Its pictures are the GPU's, so
no hashes are given:

| Stop | Emulated time (ns) | Instructions | Flips | Triangles | Left to the GPU | Read backs |
|---|---|---|---|---|---|---|
| `config-util` | 11720000003 | 1283107550 | 0 | 0 | 0 | 0 |
| `create-pilot` | 27993159563 | 1752098277 | 838 | 145986 | 0 | 0 |
| `roster` | 32590000003 | 1889363501 | 1105 | 228592 | 0 | 0 |
| `menu` | 36190000010 | 2249568296 | 1280 | 387208 | 0 | 0 |
| `instant-action` | 39990000003 | 2524896624 | 1441 | 549390 | 0 | 0 |
| `cockpit` | 97990000003 | 11133830058 | 2972 | 4172551 | 1808121 | 764 |
| `quiet` | 107990000003 | 12624095349 | 3141 | 5095032 | 2270097 | 848 |
| `arrive` | 127990000003 | 15600432553 | 3476 | 6919705 | 3184542 | 1015 |
| `fight-1` | 142990000003 | 17838200502 | 3692 | 8079016 | 3761553 | 1124 |
| `fight-2` | 157990000003 | 20077543869 | 3888 | 9236739 | 4342287 | 1222 |
| `end` | 158990000003 | 20226790809 | 3903 | 9312248 | 4379490 | 1229 |

`toadforce-opengl`, on the same card:

| Stop | Emulated time (ns) | Instructions | Flips | Primitives |
|---|---|---|---|---|
| `config-util` | 11700000003 | 1283102308 | 0 | 0 |
| `create-pilot` | 27980379383 | 1752021818 | 835 | 130164 |
| `roster` | 32576405510 | 1889177693 | 1102 | 202168 |
| `menu` | 36170000003 | 2246889848 | 1276 | 321932 |
| `instant-action` | 39970000003 | 2521615248 | 1435 | 475462 |
| `cockpit` | 97970000003 | 11130483519 | 2965 | 4094964 |
| `quiet` | 107970000003 | 12620946262 | 3133 | 5005552 |
| `arrive` | 127970000003 | 15597463177 | 3459 | 6740748 |
| `fight-1` | 142970000003 | 17833356313 | 3728 | 7830285 |
| `fight-2` | 157970000003 | 20068716941 | 4050 | 8825963 |
| `end` | 158970000003 | 20217806908 | 4073 | 8899684 |
