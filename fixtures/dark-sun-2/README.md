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

## Recompiler check

Run `intro.plan.json` with `--setup dynamic` and the same arguments as for
`s3`. This sets `core=dynamic` from power-on. The named answers also cover
the recompiler's block, instruction and native instruction counts, code
size, executed instructions and exits.

One run of main at 337ce9132 on Windows x64 translated 2,425 blocks.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000016 | 12675387 | `a1952ee1da4a6b48c3d5bcf353782b58` | `6c2fd4487df5b78e8f2680832c8785a3` | 32767 |
| 2500 | 2500000016 | 57641793 | `a1952ee1da4a6b48c3d5bcf353782b58` | `96d0a8e7ff57207d5c0bfeb6b07fd4e7` | 2996 |
| 5000 | 5000000016 | 132175411 | `66fb4385d04e3e5fc9f270929c53250d` | `f60363449cd373a7477f68847e5f68fb` | 12370 |
| 7500 | 7500000016 | 206621550 | `9868fe5f90868b33aabc59279f66134f` | `ebb2050595176d962747581a0b695205` | 12683 |
| 10000 | 10000000016 | 281309397 | `57b40cdde8357f6389937e471eab3c61` | `34519ffa88ee4664221d9fd3bef6a858` | 12508 |
| 15000 | 15000000016 | 430972278 | `f929461259c4521ddd3b1fa5df116037` | `790f8545700261901ab0755e5cae48c2` | 13889 |
