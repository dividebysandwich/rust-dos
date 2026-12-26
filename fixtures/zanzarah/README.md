# Zanzarah: The Hidden Portal (2002)

## Release and setup

The English release, 1.010, without the Steam wrapper, installed on the
built-in Windows 98 SE. `files.json` has the XXH3-128 of `ZANZARAH.EXE`,
its `BINKW32.DLL` and the install's `REGISTRY.REG`. Nothing else in the
install is checked, and that includes the game's settings and saves, so
another install can give other results.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Zanzarah` and `REGISTRY.REG`. It is C: in the machine, with an
  overlay. The game needs no disc.

## Scene: first-room-play

    python fixtures/run.py fixtures/zanzarah/first-room-play.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `ZANZARAH.EXE` from power-on. Start in the launcher
  at 15 s, with its serial boxes left empty, Escape at 45.15 s skips the
  intro, Next at 60.15 s, Single Player at 68.3 s, the first save slot
  at 74.45 s, the check mark at 82.6 s, and Escape at 112.75 s skips the
  opening film. Amy then stands in the first room with no input to
  137.75 s. A click is a move, the button down, 150 ms, and up. A key is
  held 300 ms.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_iii`, 256 MB.
  112500 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** the intro, the menus at 640x480 and the first
  room through Direct3D 7 on the ToadForce from about 115 s.
  `video.toadforce.commands` counts 963 depth fills by 40 s, in the
  intro, and 149,792 draws by 137.75 s, of which 147,180 come after
  112.75 s.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 14000 | 14000000012 | 46610274 | `f85bc273f51bdd479211fec2497e7f64` | `3226e3d869479a70b305517c98ae3045` | 0 |
| 15000 | 15000000012 | 46706200 | none | `3226e3d869479a70b305517c98ae3045` | 0 |
| 40000 | 40000000003 | 2779009523 | `c9ae1fc85a1567a3032282300a4a1bf0` | `6fe889fd2c74a34edf50f6548d94497a` | 31487 |
| 45150 | 45150000003 | 3342622684 | none | `970fb8930d386301a29fad23341380cd` | 31674 |
| 58000 | 58000000003 | 3697896811 | `6fe9a72b45d46a14e686f2a4eb498024` | `7c0b7e31b0854aa111e6543afd43b1fb` | 23549 |
| 60150 | 60150000003 | 3757449540 | none | `e91325f1f7df7cf30e4b1710225c626c` | 3654 |
| 66000 | 66010723452 | 3986493397 | `294b829c5a4723a6a748e298ab51b7b2` | `6af9819dc8d38ca38a5a3e002a01ba23` | 13002 |
| 68300 | 68310667630 | 4054248127 | none | `d329d9b89948263c2a374f86545c6908` | 6343 |
| 72000 | 72011092287 | 4220480412 | `de8d4573532f36db4bcdb83ed7112f60` | `15a7e7d9a99364e993c8a6075c68140a` | 12823 |
| 74450 | 74450000003 | 4286029979 | none | `cb375aa6f22552c51936fd27e7d6c9d8` | 5736 |
| 80000 | 80010712767 | 4435042136 | `dc1542a4bb50a842b5fdc585321f20d5` | `73b8cae55b6d3e396c2e5cff8a27b359` | 18402 |
| 82600 | 82600000003 | 4505432191 | none | `1d5104aa39efdb0290de499ef1954dbd` | 7176 |
| 90000 | 90000000003 | 4889911759 | `cbe760e41c93e564ac9f22267471d616` | `27786f725194fb7e0ac6ad5a48e637b2` | 18223 |
| 110000 | 110000000003 | 7080332882 | `7af4d2fae182005edec62751d8fe4028` | `7aef2a91a1c9d271a4f1b42e24062012` | 32767 |
| 112750 | 112750000003 | 7379221590 | none | `3be42908cecd2e79c2a7b6cb3392ff31` | 31077 |
| 120000 | 120000000003 | 8037607867 | `fbb60dc049994981cb844b9f2f208057` | `b4ba24a6b9cd9a9ed74619ecb6dc63d0` | 12902 |
| 130000 | 130000000003 | 8968425335 | `3b1952e920c194ccd94b82ec754bbe6d` | `26f955f99b5b92c20a82ad58fd333a9b` | 3891 |
| 137750 | 137750000003 | 9693249833 | `e7873c1356734ceec040649e035ab8e3` | `18a0b41cabd002462ce633164487d5ee` | 4105 |
