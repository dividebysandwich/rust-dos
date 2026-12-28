# Over the Reich

## Release and setup

The 1996 CD for Windows and Macintosh (Avalon Hill, Big Time Software),
installed with its own setup on the built-in Windows 98 SE (Complete
install, with the QuickTime 2.1.1 it brings), then the publisher's patches
1.01, 1.12 and 1.15 in this order. About shows 1.15, the last version.
`files.json` gives the XXH3-128 of the game's program, of the two QuickTime
files that show the opening films, of the registry and of the CD's image.

- `--arg installed=DIR` is the C: drive the setup and the patches left, with
  `OVRREICH` and `WINDOWS` in it, before the game's first start. It is C: in
  the machine, with an overlay.
- `--arg disc=ISO` is the CD's image, in drive D:.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE on a desktop of
800x600 in 16-bit color, a Pentium II, 64 MB and the Voodoo3 drawn in
software, with `[autoexec]` starting `OTR95`. 200000 cycles, from 1997-02-01
12:00:00. The named answers are the running program and the instruction
count, and each stop saves the sound's peak.

## Scene: opening-films

    python fixtures/run.py fixtures/over-the-reich/opening-films.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=ISO

- **What it runs:** the game's first start, whose three opening films play
  at 320x240: Big Time Software's (to about 10 s), Avalon Hill's (to about
  22 s), both in Apple Video, and the game's own.
- **What it reaches:** QuickTime 2.1's QTIM32.DLL, which decodes into a
  block of its own and draws it in strips with SetBitmapBits and BitBlt, and
  the game fix `quicktime-rpza-bars` for RPZA32.QTC
  (`fixtures/probe-quicktime-rpza`).
- **Limits:** the films only. It doesn't play the game itself.
- **Results** (`compare.py --table`), of the code this table came with.
  Two runs were identical. At 864f244c6 the stops from 6 to 21 s have
  black bars 4 pixels high at the film's rows 32 and 132 (the picture's
  192 and 292) or 232, and the pictures from 24 s on are the same.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 6000 | 6000000005 | 45768737 | `5fe2c07e7ab430f6b683e70030b93100` | `5b65c2d55b4675e400156aceffbd476b` | 32768 |
| 9000 | 9000000005 | 51857036 | `e53495163b9db5b8b287b9f89f648d94` | `17fe5d34f5715a65a8effad7d460f889` | 22015 |
| 12000 | 12000000005 | 57146958 | `991b47c09f3b13dad52a04d76ec972e8` | `1a0b0b102444ef876fbdcf5f313f41a6` | 12287 |
| 15000 | 15000000005 | 73535477 | `78da68b9159b78151eaccb9a721b1a4e` | `08ec19f4f2d80b04bde714356417db9b` | 32768 |
| 18000 | 18000000005 | 93694721 | `0dc274f4346f0e641c5b26c205bca8b2` | `4fc84ef28a40022ffaed4bc1aed34e12` | 32768 |
| 21000 | 21000000005 | 103013001 | `961b82c9cbb678d46ab7296b280e96dd` | `2b2f60520a0aa870de584b26bf9b153a` | 20735 |
| 24000 | 24000000005 | 132117535 | `11c8fb1cffffff53f354412f56343b67` | `c24126e09b79a83f83f4a7fc568c03d2` | 13920 |
| 27000 | 27000000005 | 143234537 | `335256c554b8e0f7f607b84a6c18396c` | `82dfb65a29da5242b9f136c29ca39247` | 22246 |
| 30000 | 30000000005 | 157384271 | `8a2a71e7deba129877eb1ec0eaa88841` | `91e48f7b5420d2e9c189de936b198f58` | 18992 |
| 33000 | 33000000005 | 173883043 | `29f93eae3f68b82daf80598872167848` | `498bae1b6b60e7e694682221efa5854e` | 17889 |
| 36000 | 36000000005 | 189404704 | `85416645ed75360031e6c78e39e302a0` | `d8fc9f0b84f1435c250f365873510050` | 20827 |
| 39000 | 39000000005 | 205935778 | `591e3b30dd3a67da0bcdaaf0030c08d4` | `a5c277834584e3043d21dee4f840e96c` | 19673 |
| 42000 | 42000000005 | 222128994 | `da1dc91fc3747cdb025f3bcd76439d00` | `82701f1fc53efcd9dc82eb89320d6ca6` | 20127 |
| 45000 | 45000000005 | 238145477 | `0b0cd0286bdeefaa9f8b44f7c34b79d2` | `292e327e41d3cb5fb7e852d1b681236e` | 19655 |
| 48000 | 48000000005 | 254417494 | `3e13d3e5cfd597074a230e459b2ec87a` | `547fc60beb1ced755c02efdb240dbe32` | 21510 |
| 51000 | 51000000005 | 270137431 | `ca16c2a1223bfa4972040189db72d7d0` | `ba1004b5f94f424e4d74395a4275559e` | 23924 |
| 54000 | 54000000005 | 285981666 | `79b3f3bc43ed319cbfe9eecda7b50e34` | `a830469f77f14c86a927ca8260de7b7d` | 25653 |
| 57000 | 57000000005 | 302107550 | `e23c0d039ea4b4fe7391ffa297f03a7a` | `862617cd557b28d9071cf66aae70303f` | 24133 |
| 60000 | 60000000005 | 318670367 | `303c06a21a5e07d8ad52a4bbd80eae0d` | `3cc71cea4e12fb52658bb84d1d1f71f2` | 23259 |
