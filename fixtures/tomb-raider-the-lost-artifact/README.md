# Tomb Raider: The Lost Artifact (CD)

## Release and setup

The USA release of 2000, version 1.00.000, installed from its CD on the
built-in Windows 98 SE with the setup's own choices.

- `--arg installed=DIR` is C: after the setup: `C:\Program Files\Core
  Design\Tomb Raider - The Lost Artifact`, the setup's `REGISTRY.REG` and
  its `WINDOWS` folder. The game must not have been started in it:
  `files.json` checks that there is no `config.txt`, the settings that the
  game's first start writes, and no saved game.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:. The levels
  and films stay on the disc.

## Scene: first-level

    python fixtures/run.py \
        fixtures/tomb-raider-the-lost-artifact/first-level.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the first start with its hardware dialog, whose
  settings (Direct3D, 640x480 with 16 bits, z-buffer) are taken as they
  are, the publisher's film, cut short with Escape, the title screen, a
  new game with the flight over the castle, a saved game, the climb over
  the vine-covered wall and the inventory. It ends at about 106 s.
- **Waits:** `settings` for the dialog's picture, `films` for the mode of
  640x480, and `title` and `level` for the game's open of the title's and
  the first level's file (00481DD6). The stops in the level count from
  `level`, since its picture never stands still.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_iii`, 128 MB. 300000
  cycles, from 2000-04-01 12:00:00.
- **What it reaches:** the reads and writes of CR4 that the game makes
  before it shows the dialog (#5256), Direct3D 5 on the Voodoo3 at
  640x480 with a z-buffer, the films' decoder and DirectSound. A build
  that ends the program at such an instruction never meets `settings`.

### Results

Build: main at a1af658e3 with #5239 at 67d09777d.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 2000 | 2000000003 | 163162 | none | `97e81c130ae1a5c9ab04fac1577def93` | 0 |
| settings+1000 | 3010000003 | 165488 | `ad17ea19e9ea3ef359d3557d539594fd` | `97e81c130ae1a5c9ab04fac1577def93` | 0 |
| films+10000 | 13130000760 | 762463280 | `3889d22d99fc447d45aee6a9ee106ea3` | `a1d49ff34ea676ece5c2853f2eabab2f` | 23424 |
| title+7000 | 20800000000 | 1047668100 | `d969ce2154a2135baaabbde4e2b18fa6` | `b94872a8d410fd7164d0c5279a6c4641` | 14360 |
| level+15000 | 42650001010 | 2908096434 | `5387d00e473d9f808ffbf7cff987af9e` | `d119a4fa4567db1834c562091e881134` | 14197 |
| level+45000 | 72650000063 | 5165312800 | `78a7f3749594271e2d7cdc8052bd7b54` | `0ef2f7fbfb3c2a7959d36f75b018074e` | 14398 |
| level+52000 | 79650000150 | 5461878361 | none | `8bbc9552bc5f48dc6c9c80accd772f4f` | 12817 |
| level+57000 | 84650000930 | 5691050620 | `b121e4ed0d9797557d2e2b97736f234f` | `8c3b08696e57805cc59a13faa54c5726` | 12050 |
| level+66000 | 93650001476 | 6148974069 | `f7ebaa0fb5e1cac2fd7516f19a010d6f` | `29245d0eb21c24d3770e47cd08412b75` | 9367 |
| level+71000 | 98650001533 | 6433486361 | `bf876ef892b6f7b0c21b00ce2524e5d9` | `714e53ba0b72a703ec6a73e79aba2369` | 10055 |
| level+75000 | 102650000733 | 6609652001 | `7663f1ec441953e04fd9a9105dd9255c` | `8f358302a23ef13adc4708a1a668551d` | 9605 |
| level+78000 | 105650001786 | 6746119316 | `0a566dcf81a45c8aaad1e716a815834c` | `47479ec9c5962ddda884333b2b149eb1` | 8874 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| settings | wait_frame | 2010000003 | 163182 | 0 |
| films | wait_mode | 3130000000 | 2832590 | 9 |
| title | wait_address | 13800000000 | 804222907 | 650 |
| level | wait_address | 27650000000 | 1277532603 | 2189 |
