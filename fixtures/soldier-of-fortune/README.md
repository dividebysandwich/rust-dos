# Soldier of Fortune: Platinum Edition

## Release and setup

GOG's Platinum Edition, 1.07f, without GOG's own files. `files.json` has
the XXH3-128 of the program and its libraries.

- `--arg game=DIR` is C: in the machine: the game's folder as `SOF`, and
  the install's registry as `REGISTRY.REG`, with `C:\SOF` as `Path`
  under `HKEY_CURRENT_USER\Software\Raven Software\SoF`.
- The game starts without a `SOF\USER\CONFIG.CFG`, which `files.json`
  checks. `voodoo3.conf` gives it the renderer and 800x600 on its command
  line.

## Scene: nyc1-shots

    python fixtures/run.py fixtures/soldier-of-fortune/nyc1-shots.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SOF.EXE` with `+map nyc1`, the first level, in 800x600.
  From 35 s on the player fires the shotgun in three bursts, turns left to
  a wall and walks up to it.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software, `pentium_ii`, 128 MB. 200000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the yard at the level's start, and from 49 s the
  holes that the shots left in the wall. The game draws through the built-in
  OPENGL32 with `glPolygonOffset(-0.1, -0.1)` and `glPolygonOffset(-2, -2)`.
- **Limits:** the input is at fixed times. The level is up by 30 s, and its
  first picture can't be waited for by its hash, as the polygon offset that
  the scene is for changes that picture.

### Results

Build: 4428f545b (#5709). One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 35000 | 35000000000 | 4520033217 | `95be0bba31f440f7da2094b15d5062f4` | `d93b105d63b4357bf537d836e99a2b57` |
| 38000 | 38000000000 | 4884126531 | `959ea294841fadf506242d285b0afcbe` | `68ff7ee42cc67969222fbf862cd0cba0` |
| 41000 | 41000000005 | 5212137905 | `886826c4b6c65fa22aaed1cd87f328df` | `e2552fdbacb4729b6bad3a44e4ab4a53` |
| 45000 | 45000000000 | 5630499018 | `3cba6fdd77700979ac23bc7a9eee173c` | `960f2cdb53e7663a0678082316fc6fa2` |
| 49000 | 49000000000 | 6063096131 | `3f6d5ec1e80e669fe8b108c883e41a06` | `3366b5bd1caa4318606ce5680a190b5b` |
| 52000 | 52000000000 | 6375331440 | `ab84b34415c290c6b1e3f33aac465762` | `8013c7dd1da77f59e6f4a956a74e052e` |
| 55000 | 55000000000 | 6660600506 | `7b7b4e5916e6474ffd821c859ec043c3` | `2f3282a8fdb0b5d977ae407a94908e25` |
