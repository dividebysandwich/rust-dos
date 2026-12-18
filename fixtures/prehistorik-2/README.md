# Prehistorik 2 (1993)

## Release and setup

GOG's release, without GOG's DOSBox and launcher. Its version is
unknown. The game is the `data` folder as GOG ships it. `files.json` has
the XXH3-128 of `TITUS.BAT`, `CDRUN.COM`, `PREH2\PRE2.SQZ` and
`PREH2\LEVEL1.SQZ`.

- `--arg data=DIR` is that `data` folder. It is C: in the machine,
  read-only, as a CD-ROM drive, as GOG's DOSBox setup mounts it.

## Scene: level1-start-det10000

    python fixtures/run.py fixtures/prehistorik-2/level1-start-det10000.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg data=DIR

- **What it runs:** `TITUS.BAT` from power-on. Enter at 3 s and 12 s
  through the title screens, `1` at 18 s for Beginner, Enter at 23 s,
  and level 1 from 38 s. From 40 s, two rounds of play: Right held 2.5
  s, Up, Right held 1.5 s, Left held 0.6 s, Up.
- **Setup:** `s3.conf`, an S3 card (`svga_s3`, checked at every stop),
  16 MB, a Sound Blaster 16 at 220, IRQ 7, DMA 1 and 5, as GOG's DOSBox
  setup has it. 10000 cycles, from 1995-04-11 12:34:56. The key times
  hold at 10000 cycles: at 3000 the game is still loading at 23 s, and
  at 5000 it misses the retrace.
- **What it reaches:** the title, the level's start and its first
  screens of play, with the music and sound effects through the Sound
  Blaster. The stop at 2.9 s, before any input, is the one #1732's
  check of the title music's start used.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 2900 | 2900000050 | 14364158 | `a1952ee1da4a6b48c3d5bcf353782b58` | `ce36dab7a2943a1d47efee42da65538a` | 22385 |
| 3000 | 3000000050 | 15346352 | `a1952ee1da4a6b48c3d5bcf353782b58` | `ce36dab7a2943a1d47efee42da65538a` | 9422 |
| 12000 | 12000000050 | 42006276 | `43e585978ad57cf99aa100cc82af5bf4` | `ce36dab7a2943a1d47efee42da65538a` | 7714 |
| 18000 | 18000000050 | 79730702 | `2792dfcad73295ac1f0bb016fa2f1c9a` | `ce36dab7a2943a1d47efee42da65538a` | 10705 |
| 23000 | 23000000050 | 93040438 | `7b2b3611e7a7140afb3b4270637196f7` | `f492ac723c1a88b4da7021cf8703c5f0` | 6639 |
| 30000 | 30000000150 | 110691239 | `3cbc2cc5b57c203a4874592b53aa47d9` | `cbfc415535eb3aec504a726b148a83cb` | 5091 |
| 38000 | 38000000050 | 139702836 | `3937c990af2fbe83b80827faaeeabfc3` | `7247262f5ec1de2efea44e88bcc737da` | 4979 |
| 40000 | 40000001150 | 156098721 | `3937c990af2fbe83b80827faaeeabfc3` | `562c7bfe70ee838286ec617e87353ded` | 4531 |
| 42600 | 42600003950 | 176798649 | none | `987f80e1c28b45e5c403a78b8b91bd40` | 13314 |
| 42900 | 42900000050 | 179088341 | none | `d12febf01eb12fd835d4ea264b79f28c` | 8844 |
| 44500 | 44500000050 | 191238806 | none | `9ab794788747df5ea217dddc46bd6026` | 9244 |
| 45200 | 45200004050 | 196954044 | none | `efdf3480eb763e1f7f85603010b93772` | 7817 |
| 46000 | 46000000050 | 203337158 | `302cdcb80711a0417768f4ba6f447370` | `5c10a15faaf44186595a4dec3538025a` | 8745 |
| 48600 | 48600000050 | 224051092 | none | `41dd57517a5d298a4cbff6f764075a87` | 13574 |
| 48900 | 48900004450 | 226513389 | none | `6b2084b7a00865c9d9458d66741b2c42` | 11849 |
| 50500 | 50500000050 | 238924764 | none | `9c23850079f22f5e3d8de030760a8625` | 14310 |
| 51200 | 51200000050 | 244649180 | none | `a2241958b47e14c6d1872ed70138f362` | 14097 |
| 52000 | 52000000050 | 251151805 | `8d93cd8b68916977a571ef931395561c` | `21860339a15e6e48bd9abee1c0fea128` | 13411 |

## Recompiler check

Run `level1-start-det10000.plan.json` with `--setup dynamic` and the same
arguments as for `s3`. This sets `core=dynamic` from power-on. The named
answers also cover the recompiler's block, instruction and native
instruction counts, code size, executed instructions and exits.

One run of main at 337ce9132 on Windows x64 translated 2,229 blocks.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 2900 | 2900000050 | 14364158 | `a1952ee1da4a6b48c3d5bcf353782b58` | `d4bc3ebfb0c85904d83d83c299cf3b29` | 22385 |
| 3000 | 3000000050 | 15346352 | `a1952ee1da4a6b48c3d5bcf353782b58` | `bc4f41775842132e650eb062e3ef7e45` | 9422 |
| 12000 | 12000000050 | 42006276 | `43e585978ad57cf99aa100cc82af5bf4` | `61d002a0504b1988a0ce5798fc1f9366` | 7714 |
| 18000 | 18000000050 | 79730702 | `2792dfcad73295ac1f0bb016fa2f1c9a` | `494947cc1b159bafbc025339357b6c03` | 10705 |
| 23000 | 23000000050 | 93040438 | `7b2b3611e7a7140afb3b4270637196f7` | `8470e06ebd61e436c1be04b6141e420f` | 6639 |
| 30000 | 30000000150 | 110691239 | `3cbc2cc5b57c203a4874592b53aa47d9` | `4d5cbc3520014cf4d58fc820a32325ab` | 5091 |
| 38000 | 38000000050 | 139702836 | `3937c990af2fbe83b80827faaeeabfc3` | `84e73eadc94b206f37e19f533c8a5270` | 4979 |
| 40000 | 40000001150 | 156098721 | `3937c990af2fbe83b80827faaeeabfc3` | `258bbb834dd67829e7735fcebb618fd4` | 4531 |
| 42600 | 42600003950 | 176798649 | none | `fd164037e722a068202033d978a6fff3` | 13314 |
| 42900 | 42900000050 | 179088341 | none | `b3bda4c877b84df7612c16b5c58ff208` | 8844 |
| 44500 | 44500000050 | 191238806 | none | `796e6f09dabc82b2757c1b3453acbe95` | 9244 |
| 45200 | 45200004050 | 196954044 | none | `5b10d3abb2cba02930892c088a069c41` | 7817 |
| 46000 | 46000000050 | 203337158 | `302cdcb80711a0417768f4ba6f447370` | `25ac5e7248e6f1c808a6f7186b1b0c1f` | 8745 |
| 48600 | 48600000050 | 224051092 | none | `370101c3a63563e807800c801d639484` | 13574 |
| 48900 | 48900004450 | 226513389 | none | `31b57863c2e75b32092cf18f221facb1` | 11849 |
| 50500 | 50500000050 | 238924764 | none | `33c5f47c478696c5501690a5c1f21151` | 14310 |
| 51200 | 51200000050 | 244649180 | none | `5dc5b214877fcbef77c1313ebeb7c465` | 14097 |
| 52000 | 52000000050 | 251151805 | `8d93cd8b68916977a571ef931395561c` | `b3b304a28b7d670389d80e08d4b3ffad` | 13411 |
