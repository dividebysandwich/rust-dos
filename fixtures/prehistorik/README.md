# Prehistorik (1991)

## Release and setup

GOG's release, without GOG's DOSBox and launcher. Its version is
unknown. The game is GOG's `data` folder, the content of the CD release:
`TITUS.BAT` runs `CDRUN.COM` on `PREH\PREH.SQZ`. `files.json` has the
XXH3-128 of `TITUS.BAT`, `CDRUN.COM` and `PREH\PREH.SQZ`.

- `--arg data=DIR` is that `data` folder. It is C: in the machine,
  read-only, as a CD-ROM drive, as GOG's DOSBox setup mounts it.

## Scene: level1-start-det10000

    python fixtures/run.py fixtures/prehistorik/level1-start-det10000.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg data=DIR

- **What it runs:** `TITUS.BAT` from power-on. Enter at 8 s, 14 s and
  20 s through the Titus logo, the title picture and the title, Space at
  26 s past the intro picture, and level 1 from 34 s. From 36 s: Right
  held 2.5 s, Up, Right held 1.5 s, Left held 0.6 s, Up, Right held
  2.5 s, Up, Right held 1.5 s.
- **Setup:** `s3.conf`, an S3 card (`svga_s3`, checked at every stop),
  16 MB, a Sound Blaster 16 at 220, IRQ 7, DMA 1 and 5, as GOG's DOSBox
  setup has it. 10000 cycles, from 1995-04-11 12:34:56.
- **What it reaches:** the title screens, the loading screen, and the
  first screens of level 1, with the music and sound effects through
  the Sound Blaster. The game waits in HLT for most of each frame, so
  the scene covers the CPU's halt (#4018).
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: #4018's branch at db9110ed7 (main d9a4b5337 with the branch
merged). One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 2000 | 2000000050 | 15766292 | `a1952ee1da4a6b48c3d5bcf353782b58` | `c2377360573304a09090ef1ffa7cca50` | 0 |
| 4000 | 4000000050 | 22102685 | `80fb6521d26fc4583e85387aa609c607` | `c2377360573304a09090ef1ffa7cca50` | 7100 |
| 8000 | 8000000050 | 49201100 | `4bcfff517ce76748e3212e7f389a28c8` | `c2377360573304a09090ef1ffa7cca50` | 7246 |
| 14000 | 14000000350 | 103460633 | `0514ceb8f068f3956674b894824cc2c8` | `c2377360573304a09090ef1ffa7cca50` | 7417 |
| 20000 | 20000000050 | 156512242 | `994aed4102c7c9039b1052f28571bf7b` | `c2377360573304a09090ef1ffa7cca50` | 8414 |
| 26000 | 26000000050 | 203748803 | `81e34300fe4719e2a061256ab940d478` | `c2377360573304a09090ef1ffa7cca50` | 8675 |
| 30000 | 30000000050 | 231073747 | `254b77c3983fcbe7eea2828d200ca7c0` | `c2377360573304a09090ef1ffa7cca50` | 6078 |
| 34000 | 34000000050 | 255373402 | `7c5a346c95561ef337e82b3c7e065f5b` | `c2377360573304a09090ef1ffa7cca50` | 11184 |
| 36000 | 36000000050 | 272871062 | `cace2a7c0bbe604978fbbe495833b010` | `c2377360573304a09090ef1ffa7cca50` | 11338 |
| 38800 | 38800000050 | 294686080 | `894e202dc7632f2fb672be6c661244d2` | `7742a183878461704699aadf8d1954dd` | 12010 |
| 39300 | 39300000050 | 298965732 | `25b5670e3dbc7663dd8b1b69619e18fc` | `7742a183878461704699aadf8d1954dd` | 9203 |
| 41100 | 41100000050 | 313651816 | `a1c0fdde84ba81ec7017f0bfdc89b204` | `7742a183878461704699aadf8d1954dd` | 11561 |
| 42000 | 42000000150 | 320996659 | `a0f096505e6ea4bfa9f6d135807983a2` | `7742a183878461704699aadf8d1954dd` | 9394 |
| 42500 | 42500000450 | 325017149 | `99f1ab793c72dcea9a36fe2289f2c756` | `7742a183878461704699aadf8d1954dd` | 8979 |
| 45300 | 45300001050 | 345511123 | `6b1d23c4ef79c7880c7cbd3271230359` | `d2fb405d6edf9d5430ceb3a9ee1e3403` | 11416 |
| 45800 | 45800000650 | 349473264 | `a171d1d9bacbc68d5dd7c285d71b8e29` | `d2fb405d6edf9d5430ceb3a9ee1e3403` | 8678 |
| 48600 | 48600000050 | 371607959 | `33d75edc97c3d366762111bf36d488c7` | `d2fb405d6edf9d5430ceb3a9ee1e3403` | 11334 |
