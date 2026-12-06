# Heart of Darkness (1998)

## Release and setup

Heart of Darkness (Amazing Studio / Infogrames), the US CD, version
1.1, installed with the disc's own setup on the built-in Windows 98 SE,
without its DirectX 6. No patch. The XXH3-128 of the program, of its
SecuROM library, of the setup's `REGISTRY.REG` and of the disc image
are in `files.json`. Nothing else in the install is, so another install
can give other results.

The setup keeps the game's settings in the install's `REGISTRY.REG`,
under `HKEY_LOCAL_MACHINE\Software\Amazing Studio\Heart Of Darkness`,
and the scene doesn't change them: `PAF_PATH` is `D:\paf`, so the films
are read from the CD, `FLIPPING` is 0, and `LOWMEMORY`, `PAFPRELOAD`,
`SLOWHD`, `SLOWCD` and `SLOWCPU` are -1. An install with other values
can draw and load the films in another way.

- `--arg installed=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Heart Of Darkness` and the setup's
  `REGISTRY.REG` in it.
- `--arg disc=FILE` is the game's CUE sheet, with its BIN beside it,
  which is D:.

## Scene: intro

    python fixtures/run.py \
        fixtures/heart-of-darkness/intro.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `HODWIN32.EXE`, with no input. The game shows its
  main menu, and left alone it plays its logos, credits and intro
  films from the CD. A picture every 20 s from 20 s to 240 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, the ToadForce
  drawn in software, `pentium_ii`, 64 MB, the install as C: with an
  overlay, and the disc as D:. 150000 cycles, from 1998-12-01 12:00:00.
  The audio peak is saved, and the renderer checked, at every stop.
- **What it reaches:** DirectDraw in 640x480 with 256 colours (the
  answers record the width and height), and the starts of several
  films read from the CD. #3312 counts sound underruns at the starts
  of the intro's films in a run at `cycles=auto`, from 572 s; this
  scene reaches those films sooner, at a fixed speed. At 20 s the
  main menu is on the screen, from 40 s the logos and credits, and from
  120 s the intro and its films.
- **Limits:** with `--deterministic`, the run doesn't show how fast the
  host plays the films. An underrun count needs a run in real time with
  the same configuration.

### Results

One run on main dd5c8f0d1 (XXH3-128 of the program
`9295dace5eef22b10a44e2beec40e522`).

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 20000 | 179782870 | `b843c0273dd4ab9667fe51ba0973ab8a` | 0 |
| 40000 | 258054713 | `1824a98218e82a5c872cee4942b8bd36` | 6066 |
| 60000 | 338538452 | `6c430d6379fea1ce525a776fddf7b126` | 10215 |
| 80000 | 435448338 | `42b3473eee84fb7011375f4cce9ec7dd` | 8971 |
| 100000 | 537686970 | `688953d070be7458be0d14b34ec16355` | 15735 |
| 120000 | 632066417 | `59bccc288c8e8538bb2d212a58ec6723` | 16201 |
| 140000 | 735600156 | `46905c59572cfca0e6d3b15899216af7` | 23888 |
| 160000 | 844103163 | `c5186775797adb8296b3384f7e38c86f` | 31175 |
| 180000 | 948296489 | `11a406384be8e4e7580eae631c9262b0` | 25634 |
| 200000 | 1055429971 | `39df15fb4dfdb7017d031c681e715fc6` | 17704 |
| 220000 | 1157922212 | `9ef7241f2667c614b9b99405be729526` | 17459 |
| 240000 | 1245731923 | `ad1b7c2fe638ba0033a6784ea5883deb` | 12728 |
