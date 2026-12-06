# Myth II: Soulblighter (1998)

## Release and setup

The CD, installed with its setup, patched to 1.3, then with Project
Magma's 1.8.5 update. `files.json` has the XXH3-128 of the two programs
the update leaves (`Myth II.exe`, the 1.8.5 one, and `Myth II old.exe`),
the three files in `PREFERENCES` (the plan's clicks need its 640x480
interface), the install's `REGISTRY.REG` and the disc. Nothing else in
the install is checked, so another install can give other results.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Myth II` and `REGISTRY.REG`. It is C: in the machine, with an
  overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

## Scene: willow-creek-play

    python fixtures/run.py fixtures/myth-2/willow-creek-play.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MYTHII~3.EXE`, the 1.8.5 program, from power-on.
  Space at 20.01 s, which finds the main menu already up (it is there
  at 15 s, with no intro film), New Game at 28.01 s, OK at 33.16 s
  (Willow Creek on Normal), Enter at 53.31 s leaves the briefing, a
  click at 78.31 s that comes while the level is still loading, and
  Enter at 88.46 s closes the mission's objectives. The mission then
  runs with no input to 103.46 s. A click is a move, the button down,
  150 ms, and up. A key is held 300 ms.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_ii`, 128 MB.
  112500 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** the menus, the briefing's map, the level's
  loading at 75 s, and Willow Creek through Direct3D on the ToadForce,
  with the objectives over it at 85 s and in play from 95 s.
  `video.toadforce.commands` counts 483,979 draws and 483 flips by 95
  s, and 735,036 draws and 703 flips by 103.46 s.
- **Limits:** the input is at fixed times, with no waits. No unit gets
  an order.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000012 | 137894069 | `367d96f546b7c170f43639081e9425f2` | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 32442 |
| 20010 | 20010000012 | 140606164 | none | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 30392 |
| 25000 | 25000000012 | 143319684 | `367d96f546b7c170f43639081e9425f2` | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 25917 |
| 28010 | 28010000012 | 144954977 | none | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 24917 |
| 30000 | 30000000012 | 165676210 | `91b9eccc9b41d031bc1cdff97fad9ac1` | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 14710 |
| 33160 | 33160000012 | 166658854 | none | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 27208 |
| 45000 | 45000000012 | 612540771 | `a26bc60da6f7d2d9a7a9df93ea800fd4` | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 29039 |
| 53310 | 53310000012 | 730660850 | none | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 28991 |
| 60000 | 60000000003 | 1028768256 | `f6e2a5f785e11688a53eefa2f9d0b9d6` | `89fec6e6948f7e9bca4b3dcb8ee0f05a` | 13477 |
| 75000 | 75000000003 | 1848409191 | `63d34e27b9df47819c4b337f1951ba80` | `8571bde20cc410daa382b7960de86546` | 32386 |
| 78310 | 78310000003 | 2177370728 | none | `4036b3294788edb7ad3eb34c2518373d` | 2728 |
| 85000 | 85000000003 | 2851332589 | `a05e7de577cd1d83ed8d2184fc8759b0` | `1076a0b13d7d1e0f59eac0dcaa878422` | 4119 |
| 88460 | 88460000003 | 3199947632 | none | `09f8510ce82a9547b45f270e0d657d12` | 4170 |
| 95000 | 95000000003 | 3917379998 | `4f5f9e0bc82b66e2e52ebb52f14aca1d` | `11e9103b7a071d7c66a69927227af447` | 6075 |
| 103460 | 103460000003 | 4847231029 | `169c0f194d176ff51da8c75fa9b9c993` | `2b9a551f206c80072ffa894a6604e641` | 8934 |
