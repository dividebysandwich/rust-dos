# adidas Power Soccer (1997)

## Release and setup

The English CD: a data track and audio tracks, as a CUE sheet with one BIN
file. The game's version is unknown. `setup.files.json` has the XXH3-128 of
both files.

- `--arg empty=DIR` is a folder that holds two empty folders, `WINDOWS` and
  `Program Files`. It is C: in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet. It is D:, a read-only CD.

`setup.conf`: the built-in Windows 95, a Voodoo3 drawn in software (checked
at every stop), `pentium_ii`, 128 MB, 150000 cycles, from 1999-06-01
12:00:00.

## Scene: setup

    python fixtures/run.py fixtures/adidas-power-soccer/setup.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the CD's `AUTOPLAY.EXE` from power-on, English, Install,
  every page of the InstallShield setup with its defaults, no DirectX, and
  Play at 62 s. The stops from 68 s on show the game's first films. Enter
  at 86 s and at 92 s skips one.
- **What it reaches:** CreateDirectoryA and the calls beside it with a
  wildcard in the path that `..` takes out again (`...\\*.*\..\Data`). The
  setup copies the game's data that way. On main before the fix it stops
  with "Unable to create a directory", the installed game has 3 files
  instead of 238, and its window stays black.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: 0540e2c33, the fix. One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000010 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` | 0 |
| 8000 | 8000000010 | 102581 | `28a5d7ff67609732f148ef6b7167c99a` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 13000 | 13000000010 | 263817 | `0056b76202e70ada308ec0ae713ec853` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 18000 | 18000000003 | 742665152 | `066e1fa9777644f340a028d77bb94bd9` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 26000 | 26000000010 | 744260779 | `4146d2edafb5ca46bebfd3b30e9af497` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 34000 | 34000000003 | 1942392775 | `e7ed6b9b48daa22a737bdb57920eefd5` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 50000 | 50000000010 | 3773938357 | `b6a1ca612f101dd45fe5ddcc3afe92d0` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 56000 | 56000000010 | 3774048549 | `15cca473a60ed95ac529eb530ed472ae` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 62000 | 62000000010 | 3774827538 | `5c6fe6d2f6e3aeaf3f5f68da2a3dd3f2` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 68000 | 68000000010 | 3847481605 | `7f40ed03b979abe5830dcd4b178804f4` | `b7216cb31a85844a85364d4a55f3190a` | 29952 |
| 74000 | 74000000010 | 3919678512 | `c7aabfe3e0f089198ac01eeaa3362126` | `b7216cb31a85844a85364d4a55f3190a` | 32768 |
| 80000 | 80000000010 | 3989619103 | `ea49caa3f889a576bf14c1243ffb5f69` | `b7216cb31a85844a85364d4a55f3190a` | 32768 |
| 86000 | 86000000003 | 4055413669 | `7cb73c534088c7586fb6508d8b3a35d6` | `b7216cb31a85844a85364d4a55f3190a` | 21504 |
| 92000 | 92000000010 | 4115647738 | `7f2a30188e298802b7d4628778762586` | `b7216cb31a85844a85364d4a55f3190a` | 23808 |
| 100000 | 100000000010 | 4196341125 | `2791d9dc8cda7c4ea7432026742393c9` | `b7216cb31a85844a85364d4a55f3190a` | 18432 |

Build: main at 30ff6bb17, without the fix. One run.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000010 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` | 0 |
| 8000 | 8000000010 | 102581 | `28a5d7ff67609732f148ef6b7167c99a` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 13000 | 13000000010 | 263817 | `0056b76202e70ada308ec0ae713ec853` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 18000 | 18000000003 | 742665152 | `066e1fa9777644f340a028d77bb94bd9` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 26000 | 26000000010 | 744260779 | `4146d2edafb5ca46bebfd3b30e9af497` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 34000 | 34000000003 | 1942392775 | `e7ed6b9b48daa22a737bdb57920eefd5` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 50000 | 50000000010 | 2695823019 | `7484102eaf73c8725d3185312b9fb28f` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 56000 | 56000000010 | 2696068780 | `27ada6008d62fc8346f6d49e0fb7c748` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 62000 | 62000000010 | 2696129686 | `27ada6008d62fc8346f6d49e0fb7c748` | `0c5f9485866b9c44a3b65f5294d0cb93` | 0 |
| 68000 | 68000000003 | 3573805598 | `b51a10493295171c22c46cedc2200d9a` | `b7216cb31a85844a85364d4a55f3190a` | 0 |
| 74000 | 74000000003 | 4473793390 | `b51a10493295171c22c46cedc2200d9a` | `b7216cb31a85844a85364d4a55f3190a` | 0 |
| 80000 | 80000000003 | 5373781182 | `b51a10493295171c22c46cedc2200d9a` | `b7216cb31a85844a85364d4a55f3190a` | 0 |
| 86000 | 86000000003 | 6273768974 | `b51a10493295171c22c46cedc2200d9a` | `b7216cb31a85844a85364d4a55f3190a` | 0 |
| 92000 | 92000000003 | 7173756242 | `b51a10493295171c22c46cedc2200d9a` | `b7216cb31a85844a85364d4a55f3190a` | 0 |
| 100000 | 100000000003 | 8373739366 | `b51a10493295171c22c46cedc2200d9a` | `b7216cb31a85844a85364d4a55f3190a` | 0 |
