# Dark Sun II — Wake of the Ravager

GOG release, version unknown, no additional patches. Use the installed
folder as `game`. For `disc`, copy `game.ins` as `game.cue` to a separate
folder beside copies of `game.gog` and the Ogg files from `MUSIC`. Remove
the `music\` prefixes in that copy of the sheet, keeping its line endings.
The runner needs the tracks beside the sheet.

The game runs from C: with the Sound Blaster 16 at 220, IRQ 5, DMA 1 and
5. The stops cover the opening logos through the AD&D screen.

## Intro

    python fixtures/run.py fixtures/dark-sun-2/intro.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

From power-on with no input, 30000 cycles, 16 MB and an S3 card. The
clock starts at 1995-04-11 12:34:56. C: uses an overlay and D: mounts
the disc read-only. This checks only the first 15 seconds.

### Results

One run of main at 6c76e9f86.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000016 | 12675387 | `a1952ee1da4a6b48c3d5bcf353782b58` | `d2badb68e6969fc67a6c12f4cadcb72f` | 32767 |
| 2500 | 2500000016 | 57641793 | `a1952ee1da4a6b48c3d5bcf353782b58` | `d2badb68e6969fc67a6c12f4cadcb72f` | 2996 |
| 5000 | 5000000016 | 132175411 | `66fb4385d04e3e5fc9f270929c53250d` | `d2badb68e6969fc67a6c12f4cadcb72f` | 12370 |
| 7500 | 7500000016 | 206621550 | `9868fe5f90868b33aabc59279f66134f` | `d2badb68e6969fc67a6c12f4cadcb72f` | 12683 |
| 10000 | 10000000016 | 281309397 | `57b40cdde8357f6389937e471eab3c61` | `d2badb68e6969fc67a6c12f4cadcb72f` | 12508 |
| 15000 | 15000000016 | 430972278 | `f929461259c4521ddd3b1fa5df116037` | `d2badb68e6969fc67a6c12f4cadcb72f` | 13889 |
