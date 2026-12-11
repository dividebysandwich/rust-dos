# M1 Tank Platoon II (1998)

## Release and setup

The US release of 1998 by MicroProse, on one CD (a cue sheet and a bin
file). It was installed on the built-in Windows 98 SE with the disc's
`SETUP.EXE`: Typical, the default folder
`C:\Program Files\Microprose\M1 Tank Platoon II`, no DirectX 5 and no
DirectPlay from the disc, and the registration left for later. Keep the
C: folder as setup leaves it, before the game's first start, so the
scene starts with the game's default settings (software rendering). No
patch is applied, and the game's exact version is unknown: `M1TP2.exe`
has no version resource.

- `--arg installed=DIR` is that C: folder, with `Program Files`,
  `WINDOWS` and `REGISTRY.REG`. The runner writes through an overlay.
- `--arg disc=FILE` is the disc's cue sheet, with its bin file next to
  it. It is D:, a CD drive.

`files.json` gives the XXH3-128 of `M1TP2.exe`, the `SMACKW32.DLL` it
imports, `REGISTRY.REG` and the disc's cue sheet and bin file. It also
requires `game.cfg` and `pltrcd.dat` to be absent: the game writes its
settings and its platoons there once it has run, and a folder with
them starts the scene from other settings and another roster.
`voodoo3.conf` runs the game on the built-in Windows 98 SE with
`svga_voodoo3`, `pentium_ii` and 64 MB.

## Scene: glide-battle

```sh
python fixtures/run.py fixtures/m1-tank-platoon-2/glide-battle.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc=FILE
```

- **What it runs:** the game from power-on, at 150000 cycles from
  1998-03-01 12:00:00. Escape at 29 s ends the first intro film; the
  credits film plays to its end, and the main menu is up by 105 s. The
  plan then sets Configuration's render mode to Glide, the detail to
  high and alpha blending on, makes a platoon named ALPHA (armor, 1-13
  Armor), starts the single battle Entrenched from the planner at 178
  s, leaves the planner for the commander's station at 193 s, and
  switches to the chase view (F8) at 203 s. Stops save the picture of
  each screen, and of the chase view at 208, 218 and 228 s.
- **What it reaches:** the built-in `GLIDE2X.DLL`. The game draws its
  3D world with `guDrawPolygonVertexListWithClip`, so through
  `glide::gu::clip`, and its sights and panels with `grDrawLine` and
  `grLfbLock` writes. `video.voodoo.triangles` is 50,683 at 203 s and
  678,040 at 228 s.
- **Limits:** the input is at fixed times, with no wait: the game's
  menus animate, so no picture marks them. A change that moves the
  main menu past 105 s sends the clicks to the film. Escape during the
  credits film doesn't end it.

### Results

Release build of main `f4a98949102ffc10e1d92649cc2bf9827ef883d0`. The
program's XXH3-128 is `4a8d6ad14da5078e45415aafc8a1378e`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 29000 | 29000000003 | 4329444922 | none | `80bff4a1e591d6b76db2c37093ff3031` | 32288 |
| 105000 | 105000000003 | 15581285429 | `eb746b37581dec75355677d4fb32c46b` | `75bea266bc554c689f4458bc4d4979ab` | 25976 |
| 110000 | 110000000003 | 16300619776 | `0ebc20fdfa0cf63076881a0be0ce0394` | `75bea266bc554c689f4458bc4d4979ab` | 23173 |
| 111500 | 111500000003 | 16525526273 | none | `75bea266bc554c689f4458bc4d4979ab` | 18218 |
| 113000 | 113000000003 | 16750444092 | none | `75bea266bc554c689f4458bc4d4979ab` | 18235 |
| 114500 | 114500000003 | 16975362514 | `944e949caf99b1789034c11097a9fe95` | `75bea266bc554c689f4458bc4d4979ab` | 17362 |
| 122000 | 122000000003 | 18081056590 | `8f1580c2e27982310c094cf2530b4023` | `75bea266bc554c689f4458bc4d4979ab` | 25896 |
| 128000 | 128000000003 | 18916334592 | `2e3dd1bdd9656a18d688f27b7a550eeb` | `75bea266bc554c689f4458bc4d4979ab` | 18393 |
| 130000 | 130000000003 | 19215956992 | none | `75bea266bc554c689f4458bc4d4979ab` | 17995 |
| 133000 | 133000000003 | 19664596334 | `9fee16f2f35c1f5b08892738d404d7ce` | `75bea266bc554c689f4458bc4d4979ab` | 18328 |
| 137000 | 137000000003 | 20261620691 | `fc5ab063e603b158bfa6483ae492682c` | `75bea266bc554c689f4458bc4d4979ab` | 18241 |
| 141000 | 141000000003 | 20858697217 | `8d0135d5563d4a5f728b2da1dc0e5fb9` | `75bea266bc554c689f4458bc4d4979ab` | 18233 |
| 145000 | 145000000003 | 21412852474 | `0b64120f8ee86acf176670117b8143e4` | `75bea266bc554c689f4458bc4d4979ab` | 18114 |
| 149000 | 149000000003 | 22010840907 | `91549b68377a9c0cb8e021044b241e96` | `75bea266bc554c689f4458bc4d4979ab` | 15895 |
| 154000 | 154000000003 | 22731429021 | `09a6ae164e41c5a5234dc5beaaa6860b` | `75bea266bc554c689f4458bc4d4979ab` | 28346 |
| 160000 | 160000000003 | 23588982408 | `f50c9020d00934cd2ff30e9cb8b59a05` | `75bea266bc554c689f4458bc4d4979ab` | 27027 |
| 168000 | 168000000003 | 24745085244 | `5e1f5abb600f5fe57ec301be72f7f5c8` | `75bea266bc554c689f4458bc4d4979ab` | 24496 |
| 178000 | 178000000003 | 26236006071 | `d44d05c4cb3fd5caf67687ad28a1ece9` | `80bff4a1e591d6b76db2c37093ff3031` | 16044 |
| 193000 | 193000000003 | 28470946654 | `9061dbdef8a7843eed0bf25ec01f34fc` | `80bff4a1e591d6b76db2c37093ff3031` | 4401 |
| 203000 | 203000000003 | 29712005358 | `6395deee526e7f393f5c1c8d3928b78a` | `b11ecd4cf27d5eb2271898165d69d01b` | 4369 |
| 208000 | 208000000003 | 30380176719 | `4e6777b005ed538429426f495ff067ad` | `809dbd886bbd79563bd838e3e3bc0259` | 4093 |
| 218000 | 218000000003 | 31719481152 | `58e64ec34fe1025bd36a116961dbc59e` | `57952bd3024c2e57eabcedfb127c95e0` | 4095 |
| 228000 | 228000000003 | 33065915490 | `1d8d3139e020b79410fc85fed1086e4e` | `685e867c9f641377aa22d5bf44aa1346` | 3574 |
