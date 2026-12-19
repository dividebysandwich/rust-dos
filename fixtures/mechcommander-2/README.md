# MechCommander 2

## Release and setup

Microsoft / FASA Interactive's MechCommander 2 (USA, 2001), from its CD
(CUE/BIN), with no official patch: none was found on the disc or in the
patches bucket. Installed via `D:\SETUP.EXE` (Full Install, 531.5 MB) to
`C:\Program Files\Microsoft Games\MechCommander2` on the built-in Windows
98 SE, with the initial Voodoo 3 hardware configuration completed once.
`files.json` gives the XXH3-128 of `Mc2Rel.exe`, `options.cfg`,
`REGISTRY.REG`, the cue sheet, and the disc image.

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
  menu (`main-menu`). At `main-menu+1000` it moves to and clicks
  **OPTIONS** (`400, 347`); at `main-menu+5000` it captures the highlighted
  OPTIONS button with its tooltip text.
- **Setups:** `voodoo3.conf`, built-in Windows 98 SE with an 800x600
  desktop, `pentium_ii`, 128 MB, `svga_voodoo3` drawing in software
  (checked at every stop via `video.voodoo.renderer`). 150000 cycles, from
  2001-07-01 12:00:00, `click_settle_ms` 50, with `audio_peak`.
- **What it shows:** SafeDisc 2 unpacking, `GameOS.vxd` loading
  (`MSVCRT.isleadbyte`, VMM `Out_Debug_String`, P6 `CR4.PCE`),
  `DPNET.Lobbied_Initialize` clearing `pdphConnection` (#4662), Bink video
  playback with audio, Direct3D 7 HAL setup, and the animated main menu.
- **Limits:** requires unmerged PR #4661 (three GameOS blockers) and PR
  #4663 (#4662) on top of main `c7c61d1b4`; main `45658eb32` stops before
  startup. Because the menu planet animates behind the buttons, the
  `wait_frame` hash depends on reaching the menu at the same frame. The
  click on OPTIONS at `main-menu+1000` reaches the button highlight and
  tooltip by `main-menu+5000`, before the Options dialog finishes opening.
  Gameplay in Mission 1 is not covered by this deterministic plan.

### Results

Build: combined local `--profile quick` build from `c7c61d1b4` with PR
#4661 (`4487090de`) and PR #4663 (`360e08f7b`), XXH3-128
`b93d22b1ac2ae9c830fd92254ec50ab2`, runner
`41e6932ad4990d50a181c334e4d900ca`. One run from power-on, Voodoo 3
software renderer (`--no-state-cache`).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 70000 | 70000000003 | 9514273770 | `7afd9abdc17c016598f6947f91f43641` | `53f5d2e48c4b1dbe20e5aee06a376df4` | 28566 |
| 80000 | 80000000010 | 9659642685 | `748e81dd6bbab86be62ffb756b38067e` | `8400c67f35685ffc923e2395b379efde` | 21629 |
| main-menu+1000 | 96000000010 | 10253747529 | `c7fce8f149d779dba2d8521dd376ef70` | `f781f1c9a7acaf96c2caff493d8d73b6` | 12652 |
| main-menu+5000 | 100000000010 | 10393976652 | `c012160f58078f121e07b97f86e33b36` | `09518c49933766312ebd364d43514a88` | 10898 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| main-menu | wait_frame | 95000000003 | 10216670978 | 14870 |
