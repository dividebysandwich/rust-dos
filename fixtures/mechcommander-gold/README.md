# MechCommander Gold

## Release and setup

Hasbro Interactive / MicroProse Classics Europe release of MechCommander Gold
(1999, disc volume label `NOUVEAU`, `MCX.EXE` `FileVersion 2, 99, 7, 2601`).
No official patch was found on the disc, in the source archive, or in the R2
`patches` bucket (`prefix "Mech"` returned empty).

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

- **What it runs:** `MCEditor.exe` from power-on under built-in Windows 98 SE
  (`svga_voodoo3`, `pentium_ii`, 128 MB, `win32_desktop=800x600`, 150000 cycles,
  start time `1999-06-01 12:00:00`, `click_settle_ms: 50`).
- **Inputs:** clicks **Solo Mission Editor** at (400, 350) at 12 s,
  **New Mission** at (400, 250) at 15 s, and **OK** at (350, 422) at 18 s,
  then captures the open editor map and **Map Features -> Terrains** palette at
  30 s.
- **What it shows:** `COMCTL32.ImageList_Create` with `ILC_COLOR8` and
  `ImageList_Add` for the Mission Editor's top toolbar icons and 13 terrain
  thumbnails (#4645, fix PR #4646). On `main` at `45658eb32`, the 13 terrain
  thumbnails collapse to 7 of the 20 static Windows system colors. With PR #4646
  (`601870014`), the image lists adopt the source 8-bit DIB sections' color
  tables as Windows 98 SE does.

### Results

From power-on with `--no-state-cache` and `RUST_DOS_VOODOO_THREADS=0`:

| Stop (ms) | Emulated time (ns) | Instructions | `main` (`45658eb32`) picture | PR #4646 (`601870014`) picture |
|---|---|---|---|---|
| 12000 | 12000000010 | 2394793 | `3f948a8012a3cd8574bd4203310355c2` | `3f948a8012a3cd8574bd4203310355c2` |
| 15000 | 15000000010 | 2472491 | `c1928bf22c05892a4f68a85eddf32c4a` | `c1928bf22c05892a4f68a85eddf32c4a` |
| 18000 | 18000000010 | 2571685 | `3f548d5db06ac7cac3cbbeeee461a721` | `3f548d5db06ac7cac3cbbeeee461a721` |
| 30000 | 30000000010 | 685151901 | `636f641bee7fca7e6b52d38a93768354` | `91bb9a22aad9be7565ac5b53a4d94400` |

Executable XXH3-128 hashes: `main` (`45658eb32`): `26b87a5ec98c731a9f90f30960054891`;
PR #4646 (`601870014`, quick build): `37a234661372a830a80ac268322c7698`.

`fixtures/compare.py`: stops 0-2 are identical; stop 3 differs in 36814 pixels
by up to 90 per channel (29815 in **Map Features -> Terrains** and 6999 in the
top toolbar). Named answers (`video.name`) match at all 4 stops.
