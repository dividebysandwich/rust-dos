# Jane's WWII Fighters (1998)

## Release and setup

The OEM release displays version 1.03F (Nov 10 1998). Install from
Disc 1 (`WWII_DISC1`) on built-in Windows 98 SE with `D:\SETUP.EXE`.
Choose Full and the default destination and program group. Skip online
registration. Keep the installation before launching the game so the
scene starts with the game's default settings.

- `--arg installed=DIR` is the C: folder from setup, with
  `Program Files\Jane's Combat Simulations\WWII Fighters` and
  `REGISTRY.REG`. The runner writes through an overlay.
- `--arg disc=FILE` is the original Disc 2 CUE sheet with its BIN
  beside it. It has one `MODE2/2352` track and volume `WWII_DISC2`.
  The runner mounts it read-only as D:.

The scene uses built-in Windows 98 SE, Voodoo3 with its software
renderer, Pentium II, 128 MB and a US keyboard. It starts at
2000-01-03 12:00:00 with 100000 cycles.

## Scene: Fly Now

```sh
python fixtures/run.py fixtures/janes-wwii-fighters/fly-now.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc=FILE
```

The plan starts the installation's Fly Now mission from power-on.
It switches from the cockpit to the chase camera, banks left and
opens the in-flight map. The scene draws through the built-in
`GLIDE2X.DLL`. Over the ten emulated seconds from the chase view
to the bank, the card draws 343,090 triangles and receives 626,957
bus writes.

### Results

Release build: `43c733ab9e63c2d2ad778375f16efd7efc9860bc`.
The shared Windows executable's XXH3-128 is
`7ac394f3ee3aefc09b555342756d9223`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 65000 | 65000000000 | 5705714965 | `a7ea34889a7f699b6ea558a98412730e` | `3705a5360eb52509bc83bbcc6e3b4d78` | 32768 |
| 75000 | 75000000000 | 6477764771 | `d1d958f423cd76ee4e2dd3f14fd3de63` | `57a975a9f3958beb99cbd8ae61ebdd6a` | 32767 |
| 85000 | 85000000000 | 7347131038 | `40e7826439c95deb063148fb71750c7b` | `72fc87ffce6e6eca2b665985766fbcb8` | 32768 |
| 92000 | 92000000000 | 8036898897 | `653bfe5630db54807649a627f881d6b5` | `3c4ff9c57426061b955fa88b020df541` | 20846 |
