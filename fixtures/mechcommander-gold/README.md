# MechCommander Gold

## Release and setup

Hasbro Interactive / MicroProse Classics Europe release of MechCommander Gold
(1999, disc volume label `NOUVEAU`, `MCX.EXE` `FileVersion 2, 99, 7, 2601`).
No official patch was found on the disc, in the source archive, or in the
patches bucket (`prefix "Mech"` returned empty).

The install was performed with the disc's `CLASSIC.EXE` -> `AUTORUN.EXE`
InstallShield setups under built-in Windows 98 SE, installing all components
including the Mission Editor (`MCEditor.exe`) to
`C:\Program Files\MicroProse\MCX`.

- `--arg game=DIR` is the C: drive folder containing the installed game and
  `REGISTRY.REG` as left by the setup.
- `--arg disc=FILE` is the CD's cue sheet (`MechCommander Gold (Europe).cue`),
  mounted read-only as D:.

`files.json` lists the XXH3-128 hashes of `REGISTRY.REG`, `MCX.EXE`,
`MCEditor.exe`, `SMACKW32.DLL`, `MCCONFIG.DLL`, the cue sheet, and the raw
`.bin` track image.

## Scene: mission-editor-terrains

    python fixtures/run.py \
        fixtures/mechcommander-gold/mission-editor-terrains.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MCEditor.exe` from power-on under built-in Windows 98
  SE (`svga_voodoo3`, `pentium_ii`, 128 MB, `windows_resolution=800x600`,
  150000 cycles, start time `1999-06-01 12:00:00`, `click_settle_ms: 50`).
- **Inputs:** waits at 1 s for `wait_frame` `editor-start`, clicks **Solo
  Mission Editor** at (400, 350) 200 ms later and waits for `solo-menu`, clicks
  **New Mission** at (400, 250) 200 ms later and waits for `new-mission-dialog`,
  clicks **OK** at (350, 422) 200 ms later, and captures the open editor map and
  **Map Features -> Terrains** palette at `new-mission-dialog+12000`. Then it
  points at the toolbar's **Rotate** (223, 55) and **Damage** (427, 55) buttons
  and captures their tooltips at `+14000` and `+16000`.
- **What it shows:** `COMCTL32.ImageList_Create` with `ILC_COLOR8` and
  `ImageList_Add` for the Mission Editor's top toolbar icons and 13 terrain
  thumbnails (#4645, fix PR #4646, merged into `main`). On `main` at
  `45658eb32`, the 13 terrain thumbnails collapse to 7 of the 20 static Windows
  system colors. With PR #4646 (`721944cee`), the image lists adopt the source
  8-bit DIB sections' color tables as Windows 98 SE does.
- **Limits:** covers `MCEditor.exe` startup through opening a new mission map
  and the **Map Features -> Terrains** palette; does not exercise `MCX.EXE`
  gameplay or software-vs-GL ToadForce paths.

### Results

From power-on with `--no-state-cache` and `RUST_DOS_VOODOO_THREADS=0`:

| Stop | Emulated time (ns) | Instructions | `main` (`45658eb32`) picture | PR #4646 (`721944cee`) picture | `video.name` |
|---|---|---|---|---|---|
| `boot` (1000 ms) | 1000000010 | 261729 | `ff21e37af5386ec0471d201b6f35cdac` | `ff21e37af5386ec0471d201b6f35cdac` | `Banshee 800x600x16` |
| `editor-start+200` | 3230000010 | 2370437 | `3f948a8012a3cd8574bd4203310355c2` | `3f948a8012a3cd8574bd4203310355c2` | `Banshee 800x600x16` |
| `solo-menu+200` | 3550000010 | 2437846 | `c1928bf22c05892a4f68a85eddf32c4a` | `c1928bf22c05892a4f68a85eddf32c4a` | `Banshee 800x600x16` |
| `new-mission-dialog+200` | 3870000010 | 2530864 | `3f548d5db06ac7cac3cbbeeee461a721` | `3f548d5db06ac7cac3cbbeeee461a721` | `Banshee 800x600x16` |
| `new-mission-dialog+12000` | 15670000010 | 685106515 | `636f641bee7fca7e6b52d38a93768354` | `91bb9a22aad9be7565ac5b53a4d94400` | `Banshee 800x600x16` |

The tooltips are the same in main at 08fe71741 and in PR #5362:
`ec84dce82ffd5addfce3f3a4d29e38e5` for `rotate-tip` and
`412465ccf3511dea0b9fc3fbccbfe115` for `damage-tip`.

Waits (identical on both `main` and PR #4646, `+0 ns`, `+0` instructions).
The hashes are the plan's, from main at 8425db521, which draws the dialogs'
MS Sans Serif in its own shape, and for `editor-start` from main at
08fe71741, where the focused button has the default one's frame:

| Wait | `wait_frame` hash | Met at (ns) | Waited (ms) | Timeout (ms) |
|---|---|---|---|---|
| `editor-start` | `f2b3ec16ae090160a3728bda` | 3030000010 | 2020 | 15000 |
| `solo-menu` | `a2e31e5fadb3de291dd29c95` | 3350000010 | 10 | 15000 |
| `new-mission-dialog` | `3acab0d91e7ef2267a6b4854` | 3670000010 | 10 | 15000 |

Executable XXH3-128 hashes: `main` (`45658eb32`): `26b87a5ec98c731a9f90f30960054891`;
PR #4646 (`721944cee`, `cargo build --profile quick`): `74b75099a19b017ba3c12c2a5746bc92`.

`fixtures/compare.py`: stops 0-3 are identical; stop 4 (`new-mission-dialog+12000`)
differs in 36814 pixels by up to 90 per channel (29815 in **Map Features ->
Terrains** and 6999 in the top toolbar). Named answers (`video.name`) match at
all 5 stops, and all 3 waits match at the same emulated times and instruction
counts.
