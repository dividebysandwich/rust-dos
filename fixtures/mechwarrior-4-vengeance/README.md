# MechWarrior 4: Vengeance

## Release and setup

USA 2-disc retail release of MechWarrior 4: Vengeance (2000, Microsoft / FASA
Interactive). No official patch was found on Disc 1, on Disc 2, or in the
patches bucket (`prefix "Mech"` returned empty).

Installed with Disc 1's `SETUP.EXE` (swapping to Disc 2 during installation)
under built-in Windows 98 SE with PR #4668
(`HKLM\Software\Microsoft\Windows\CurrentVersion\Fonts` present in the registry
seed so `SETUP.EXE` registers all four bundled TrueType fonts: `ABAEXBC.TTF`,
`ARLRDBD.TTF`, `MICROSBE.TTF`, and `VERDREF.ttf` in `REGISTRY.REG`).

- `--arg game=DIR` is the C: drive folder containing the installed game and
  `REGISTRY.REG` as left by the setup (no created pilot profiles).
- `--arg disc=FILE` is Disc 1's cue sheet
  (`MechWarrior 4 - Vengeance (USA) (Disc 1).cue`), mounted read-only as D:.

`files.json` lists the XXH3-128 hashes of `REGISTRY.REG`, `mw4.exe`,
`MW4.ICD`, the four installed TTFs, the Disc 1 cue sheet, and the raw Disc 1
`.bin` track image.

## Scene: roster

    python fixtures/run.py \
        fixtures/mechwarrior-4-vengeance/roster.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MW4.EXE` from power-on under built-in Windows 98 SE
  (`svga_voodoo3`, `pentium_ii`, 128 MB, `win32_desktop=800x600`, 150000 cycles,
  start time `2000-11-22 12:00:00`, `click_settle_ms: 50`).
- **Inputs:** waits at 1 s for `wait_frame` `config-util`, clicks **Continue**
  at (540, 295) 200 ms later and waits for `eula`, clicks **Accept** at
  (245, 495) 200 ms later, captures the intro FMV at `eula+10000` and presses
  Escape (`hold_ms: 100`), captures **CREATE PILOT PROFILE** at `eula+16000` and
  clicks **CANCEL** at (540, 410), and captures the **Roster** screen at
  `eula+18000`.
- **What it shows:** `MW4.ICD` and `GameOS.vxd` clearing the three GameOS
  startup blockers (#4355, fix PR #4661): `MSVCRT.isleadbyte`, VMM
  `Out_Debug_String` (`0001_00C2h`, logging
  `[VMM] Out_Debug_String: In GetVersion!!!`), and `CR4.PCE` (bit 8) preserved
  across real-mode transitions. On `main` (`d6bc4bae3`), `MW4.ICD` fails at
  startup before the Configuration Utility dialog (`ExitProcess(0xFF)`). With
  PR #4661 (`b738224eb`) and PR #4668's font registry entries, the scene runs
  cleanly through the opening FMV and into the 3D-backed Roster screen (957
  flips and 175,100 triangles drawn by the Voodoo3 software renderer at
  `eula+18000`).
- **Limits:** covers startup through the Roster screen on `svga_voodoo3` in
  software mode only; does not enter a mission, exercise `svga_toadforce`, or
  re-run `SETUP.EXE` (where `MICROSBE.TTF` glyph distortion is tracked in
  #4667).

### Results

From power-on with `RUST_DOS_VOODOO_THREADS=0`:

| Stop | Emulated time (ns) | Instructions | `main` (`d6bc4bae3`) | PR #4661 (`b738224eb`) picture | `video.name` |
|---|---|---|---|---|---|
| `boot` (1000 ms) | 1000000010 | 40472642 | `feef2975886fc46ee011934d8086fadb` | `feef2975886fc46ee011934d8086fadb` | `Banshee 800x600x16` |
| `config-util+200` | 11720000003 | 1283111326 | incomplete (`config-util` timeout) | `c881ce48ba7ac034d18faba2786bbe17` | `Banshee 800x600x16` |
| `eula+200` | 12190000010 | 1323307312 | not reached | `91c930e6b1526fcc14ec97685d21a5b0` | `Banshee 800x600x16` |
| `eula+10000` | 21998143603 | 1453279347 | not reached | `796eef1da045d7d4b96cac50e096d1b8` | `Banshee 800x600x16` |
| `eula+16000` | 28003263950 | 1753620470 | not reached | `dc4839bd30f7821fd27936d0b83d81d1` | `Banshee 800x600x16` |
| `eula+18000` | 29990000003 | 1802663277 | not reached | `1321e7d52624ef0cf8fb91b63377bb06` | `Banshee 800x600x16` |

Waits on PR #4661 (`b738224eb`):

| Wait | `wait_frame` hash | Met at (ns) | Instructions | Waited (ms) | Timeout (ms) |
|---|---|---|---|---|---|
| `config-util` | `cfbda40f789884352b218d71` | 11520000003 | 1253111774 | 10509 | 25000 |
| `eula` | `7148f60b77c89ecd00e1946b` | 11990000010 | 1323298625 | 160 | 10000 |

Executable XXH3-128 hashes:
- `main` (`d6bc4bae3`): `cb7d15756270bf32662bcdc6cc3b950f`
- PR #4661 (`b738224eb`, `cargo build --profile quick`): `afa6a10a75f1230cc4760f06a7b4623d`
- Combined release build (`4c4bad1bb`, `origin/main` `c7c61d1b4` + PR #4661 + PR #4668): `8d9e90cb4159b6fd9f078ac8ba7549fc`

`fixtures/compare.py`:
- `main` (`d6bc4bae3`) vs PR #4661 (`b738224eb`): not comparable because `main` stops incomplete at `config-util` after logging `MW4.ICD needs MSVCRT.DLL's function isleadbyte (called from 0041E030)` and `ExitProcess(000000FF)`.
- Combined release build (`4c4bad1bb`) vs PR #4661 (`b738224eb`): `identical` (0 of 6 stops differ, 0 of 2 waits differ, `+0 ns`, `+0` instructions, named answers match at all 6 stops).
