# MechCommander 2

## Release and setup

Microsoft / FASA Interactive's MechCommander 2 (USA, 2001), from its CD
(CUE/BIN), with no official patch: none was found on the disc or in the
patches bucket. Installed via `D:\SETUP.EXE` (Full Install, 531.5 MB) to
`C:\Program Files\Microsoft Games\MechCommander2` on the built-in Windows
98 SE, with the initial Voodoo 3 hardware configuration completed once.
`Mc2Rel.exe` version resource: `00,1,6,2522` (`MechCommander 2 Game
Executable`). `files.json` gives the XXH3-128 of `Mc2Rel.exe`,
`binkw32.dll`, `options.cfg`, `orgprefs.cfg`, `sniff.dat`,
`REGISTRY.REG`, the cue sheet, and the disc image. No standalone
`GameOS.vxd` is present in the installed game folder.

- `--arg game=DIR` is the installed C: drive folder, with `Program Files`,
  `WINDOWS`, `REGISTRY.REG`, and post-configuration `options.cfg`,
  `orgprefs.cfg`, and `sniff.dat`. It is mounted as C: with an overlay.
- `--arg disc=FILE` is the CD's cue sheet (`MechCommander 2 (USA).cue`),
  mounted read-only as D:. SafeDisc 2 reads the disc image on launch.

## Scene: main-menu

    python fixtures/run.py \
        fixtures/mechcommander-2/main-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `Mc2Rel.exe` from power-on. Stop at 70 s captures the
  Microsoft intro film and presses Escape; stop at 80 s captures the FASA
  Interactive logo, presses Escape, and queues `wait_frame` for the main
  menu (`main-menu`, `timeout_ms` 45000). At `main-menu+1000` (`limit_ms`
  140000) it sends a single left mouse click at `400, 347` (**OPTIONS**)
  with `click_settle_ms` 50; at `main-menu+5000` (`limit_ms` 150000) it
  captures the highlighted OPTIONS button with its tooltip text.
- **Setups:** `voodoo3.conf`, built-in Windows 98 SE with an 800x600
  desktop, `pentium_ii`, 128 MB, `svga_voodoo3` drawing in software
  (checked at every stop via `video.voodoo.renderer`). 150000 cycles, from
  2001-07-01 12:00:00, `click_settle_ms` 50, with `audio_peak`.
- **What it shows:** SafeDisc 2 unpacking, `GameOS.vxd` loading
  (`MSVCRT.isleadbyte`, VMM `Out_Debug_String`, P6 `CR4.PCE`),
  `DPNET.Lobbied_Initialize` clearing `pdphConnection` (#4662), Bink video
  playback with audio, Direct3D 7 HAL setup, and the animated main menu.
- **Limits:** because the menu planet animates continuously behind the
  buttons, `wait_frame` (`timeout_ms` 45000, ~3x the 14870 ms wait)
  depends on reaching the menu at the same frame. The combined settled
  click on OPTIONS at `main-menu+1000` (`delivered_ns` 110 ms after
  `sent_ns`) reaches the highlighted button and its tooltip by
  `main-menu+5000`, before the Options dialog finishes opening. Gameplay
  in Mission 1 is not covered by this deterministic plan.

### Results

Build: `--profile quick` build of `origin/main` `fa02a7e75` (includes
#4661, #4663, and #4668), XXH3-128 `5226570d2e9deaf2c008503ae4caab76`,
runner `41e6932ad4990d50a181c334e4d900ca`. Replayed from power-on with
`--no-state-cache` (Voodoo 3 software renderer).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 70000 | 70000000003 | 9514273770 | `7afd9abdc17c016598f6947f91f43641` | `0201ac4ed125d3a89c41868f171f67ae` | 28566 |
| 80000 | 80000000010 | 9659642685 | `748e81dd6bbab86be62ffb756b38067e` | `f68afe3bb123071a82f653f2eea1e7c2` | 21629 |
| main-menu+1000 | 96000000010 | 10253747529 | `c7fce8f149d779dba2d8521dd376ef70` | `c05a2c26c59d66b7d087f9ba4d5bb427` | 12652 |
| main-menu+5000 | 100000000003 | 10826542539 | `89d0f6e3a22c5e96b09a1f0bd2ff0ba4` | `8a425aa60685ab3576f67aaed9c356a6` | 10963 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| main-menu | wait_frame | 95000000003 | 10216670978 | 14870 |
