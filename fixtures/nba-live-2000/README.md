# NBA Live 2000

## Release and setup

English retail CD, volume `NBA2000`, with `NBAWIN.EXE` file version
1.0.0.4. Mount the original BlindWrite descriptor with its data file
beside it. Run `D:\AUTORUN.EXE` in built-in Windows 98 SE, choose the
Typical install and the default destination, and choose Register Later.
The installer sees the built-in DirectX version and skips its own.

- `--arg installed=DIR` is the C: folder from setup, with
  `Program Files\EA SPORTS\NBA Live 2000` under it. The runner makes a
  writable copy.
- `--arg disc=FILE` is the original `.b6t` descriptor, with the
  `.b6i` beside it. The runner mounts it read-only as D:.

## Scene: opening

```sh
python fixtures/run.py fixtures/nba-live-2000/opening.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc=FILE
```

The scene starts `NBAWIN.EXE` from power-on, lets the opening movie play,
then accepts the default Knicks vs. Spurs lineup. It reaches the arena
through built-in `GLIDE3X.DLL`, using the game's default detail preset.
The plan uses a Voodoo3 in software, a Pentium II, 128 MB, and 250000
cycles/ms, starting at `2000-01-03 12:00:00`. It counts submitted
triangles in `video.voodoo.triangles` and records mixed audio peaks.
The last stop shows the first possession, five seconds into the first
quarter by the game's clock.

### Results

On `57f00d887`, the Voodoo3 counter rises from 12,173,037 to 15,384,669
triangles in the 12 emulated seconds from jump ball to the first
possession. The log shows calls to `GLIDE3X._grDrawTriangle@12` and
`GLIDE3X._grAADrawTriangle@24`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 210000 | 210013622314 | 50429444570 | `dcecd3229793b773fe486625c534cddd` | `9b3d7e349d79296fc4e2f0a2329d715f` | 32331 |
| 214000 | 214000716490 | 51272102482 | `ee393a76af8584f9f31195952a2cc7bd` | `fe4fed13fdbb77725ff8ebb3d821b788` | 14166 |
| 218000 | 218000000002 | 51986840440 | `0eb57c7df3dbc0340435474b127921d9` | `9b444cb7ec45d85c2c0c7357873fee12` | 10389 |
| 262000 | 262000000002 | 61013487206 | `965349db46c7b98c801149135d293b47` | `b874921d4e2278927e99886a7441a348` | 23077 |
| 311000 | 311000000002 | 70038287823 | `e088bd159b86c3a3fc5921c0b3c02e7a` | `2f45c32cc2c004ae0118131e70947732` | 24336 |
| 321000 | 321000000002 | 71995022192 | `98c8e959e9ed01bd1eb935dda65b8110` | `a75cc7b72101964fe90cb01c6cf26266` | 27285 |
| 333000 | 333000000002 | 74536936244 | `701beb7c356481997da3a15e2cec1263` | `ce0b32a9af925248b4260a46559d4985` | 18462 |
