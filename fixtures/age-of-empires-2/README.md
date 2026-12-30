# Age of Empires II: The Conquerors (2000)

## Release and setup

The Age of Kings (1999) and The Conquerors expansion (2000) from their
CDs, each installed with its own setup on the built-in Windows 98 SE.
The versions are unknown: they aren't checked beyond the hashes in
`files.json`, which has The Conquerors' program and the `age2_x1.icd`
beside it, the three `.drs` archives the menus and the game read, the
install's `REGISTRY.REG`, and the expansion's disc.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Microsoft Games\Age of Empires II` and `REGISTRY.REG`. It is C:
  in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of The Conquerors' CD, which is D:.

The program reads the disc at its start, and on builds without #2854 it
stops there with "Cannot locate the CD-ROM".

## Scene: aoc-menu

    python fixtures/run.py fixtures/age-of-empires-2/aoc-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `AGE2_X1.EXE` from power-on. Accept on the license
  agreement of the first run at 20 s, Escape at 40, 50 and 60 s through
  the intro films, Single Player at 70 s, the new player `Tester` at 80
  s, Saved and Recorded Games at 90 s, the recorded game "Castle Age
  Warfare" at 100 s and OK at 103 s. The recorded game then plays to 200
  s with no input. A stop every 10 s from 20 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3
  (checked at every stop), `pentium_ii`, 128 MB. 150000 cycles, from
  2000-09-01 12:00:00.
- **What it reaches:** the menus at 800x600, then the recorded game's
  map scrolling from 110 s. `/api/win32` `page_file` counts the pages
  read into views of mapped files (`view_reads`): 219 by 70 s and 1087
  by 200 s.
- **Limits:** the input is at fixed times, with no waits. The main menu
  is there from 50 s, so the Escapes at 50 and 60 s find no film to
  skip.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000010 | 959616419 | `e1e7f942f4d1245da2da367921a8ed36` | `d1869b9a174f35968a0a2bbfad827cf3` | 0 |
| 30000 | 30000000010 | 1002004288 | `c2b0b774c13e70ecad08bbae41e2a7db` | `39f8e12248b20d59ff14512a7f40fde3` | 19200 |
| 40000 | 40000000010 | 1002748677 | `6f5a3124c9cf54368480ca40c3bc0afd` | `b71461f72b39fbde993fbcafe18a2767` | 27392 |
| 50000 | 50000000003 | 2497807782 | `a62b7447fe094b0e187b12b7cc75634c` | `9cb365b7b4388bf25224a8ab5a271eb2` | 16836 |
| 60000 | 60000000003 | 3996925779 | `a62b7447fe094b0e187b12b7cc75634c` | `9cb365b7b4388bf25224a8ab5a271eb2` | 16808 |
| 70000 | 70000000003 | 5495613200 | `a62b7447fe094b0e187b12b7cc75634c` | `9cb365b7b4388bf25224a8ab5a271eb2` | 11204 |
| 80000 | 80000000003 | 6993671994 | `ad3044565398a534544318b86bd5ebb0` | `98ee6aa3aca6f7aa49c6aaa735469109` | 18271 |
| 90000 | 90000000003 | 8487752882 | `9ef94ebb7d548aa537bbdc1b605fd781` | `8182327d1ef79d5916f30bda4ac763ef` | 17696 |
| 100000 | 100000000003 | 9958635917 | `e2288961b8f897c1cb97eea27fdab8e4` | `e00adfd8a32c8b519ca3b0e588ee181b` | 13140 |
| 103000 | 103000000003 | 10408602225 | `a0eeed5416eaf32767740913e6d9c6ab` | `04476232798c77efae828813acbd0944` | 0 |
| 110000 | 110000000003 | 11397458687 | `4f8ab773683d2713b987a6cede900ea8` | `219e19a13d671c2acef40661505fc9c5` | 13142 |
| 120000 | 120000000003 | 12769877274 | `60f05c2dfa20985361fbd078dd9a83df` | `bc05ced0cad0c3c4f924930342f15a70` | 10363 |
| 130000 | 130000000143 | 14141199004 | `650af09f71c684012a1411df4771a0d9` | `3cbe140d02fe4db2b41ed522d63f109a` | 9866 |
| 140000 | 140000000003 | 15506556353 | `a6ba26fd585328134acbf513d75b6279` | `976a66ad6c602f3d7c1883b3b5336328` | 11902 |
| 150000 | 150000000003 | 16876601110 | `5126d2892f1d2b2e8b514483a2517f71` | `c142f5a5605dd7305b185f5e98e81502` | 6046 |
| 160000 | 160000000003 | 18260251524 | `f5ad4ab825332ead73e987f2ea4563a4` | `b6d08e8eb079c1c3e85b02bf2ac36a36` | 7719 |
| 170000 | 170000000010 | 19632224628 | `f0138f0b9f9d6fd39d56ea933d747b99` | `ea5d9f565bdcaad8577e7dfe96ca21f1` | 8560 |
| 180000 | 180000000003 | 21001915408 | `9e25a50a8aec67abe970ca6d44a7c7dc` | `e7ad352eccf0a4837b9ac9f690d0447b` | 6516 |
| 190000 | 190000000003 | 22373581308 | `963d5f4f70ed24274e76d9c09763f18a` | `25cc48df103c122d677bdb3f5f3cbcc3` | 4638 |
| 200000 | 200000000003 | 23741502856 | `4eb64cbfa23d568fdde7207e290cccca` | `153871ce604576b50e3b4c8f24de44d5` | 8291 |

## Scene: late-war

    python fixtures/run.py fixtures/age-of-empires-2/late-war.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the start of `aoc-menu` up to the list of recorded
  games, then OK for the first, "A Narrated Battle", which the disc
  installs. From 125 s to 425 s the plan clicks Next Chapter 13 times, 25 s
  apart, which leads to a war of three players late in their game. It then
  plays to 510 s with no input.
- **Setup:** as `aoc-menu`'s.
- **What it reaches:** large armies: the player shown has a population of
  185 to 197 from 450 s on. It is this game's heaviest scene here for the
  processor, and the one to time.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at 0dd64c1e0. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000010 | 959751944 | `80ebf4fc021af6f4a209510bd69c259b` | `694c654c1bbc551d55852b5da92bae6f` | 0 |
| 30000 | 30000000010 | 1002142818 | `c2b0b774c13e70ecad08bbae41e2a7db` | `c6d9677c61165f075e42026e9ca052f9` | 19200 |
| 40000 | 40000000010 | 1002886858 | `6f5a3124c9cf54368480ca40c3bc0afd` | `c4df1ffb89d75185a5d0da47fbc39f5d` | 27392 |
| 50000 | 50000000003 | 2497945544 | `cc7354c559f5ae1eaf9a262bd9ee6de9` | `68993d47fb3eb28bffca6c62b8e4864a` | 16752 |
| 60000 | 60000000003 | 3997063541 | `cc7354c559f5ae1eaf9a262bd9ee6de9` | `68993d47fb3eb28bffca6c62b8e4864a` | 16816 |
| 70000 | 70000000003 | 5495750962 | `cc7354c559f5ae1eaf9a262bd9ee6de9` | `68993d47fb3eb28bffca6c62b8e4864a` | 11203 |
| 80000 | 80000000003 | 6993809734 | `62438f15224269cb92c8d3f36be96f35` | `a55b301bb32dc5df746963acd3089c0a` | 18256 |
| 90000 | 90000000003 | 8487890622 | `9eea780e89036f1edfcf6bc4177bc144` | `e5463b5a1ab8ddeef6212dfad5d13fa8` | 17702 |
| 100000 | 100000000003 | 9958773585 | `043c67bfd55617f7901e2307b8066afe` | `b7296690b53de38f7aa3cdf9b1e47b4c` | 13140 |
| 125000 | 125000000003 | 13417210412 | `b69a28ad7ef617bcef3545e63aef54b3` | `92365c3b2230dd3d7e0865babcc210ac` | 13142 |
| 150000 | 150000000003 | 16855269696 | `fa5e5c041d40d16b4ab5510a6e0a86b3` | `287769b7c2f6d6caf812c403e273c176` | 11963 |
| 175000 | 175000000003 | 20296571190 | `a5d3c9917f836248ae4cfba320a00f8f` | `69d0e8855fe60eb4a4349c73f3307e59` | 11351 |
| 200000 | 200000000003 | 23756300663 | `5c10065132aa955bb71b49e3708d6286` | `4ff9eaa293322723e10c2fac9c02d421` | 11268 |
| 225000 | 225000000003 | 27211162191 | `1b08b50ad241178e2a986eefdf1074f9` | `ca7b517660a7d9e776656fd0df5ef2f8` | 19134 |
| 250000 | 250000000003 | 30681741537 | `a8829d1e8efe93b4a3836201157debf1` | `6b6e1ba2d023f1d342da05d419ac2359` | 11739 |
| 275000 | 275000000003 | 34153471218 | `51e23d9f2e4e2e14cf6030c1b429aff3` | `edfcf37149342d74baf53895a6f4c814` | 11681 |
| 300000 | 300000000003 | 37632470203 | `057eb517e9c02d2507ae2e42646c6dfe` | `d756a209b85d183313c94b6b27b2ea3b` | 13114 |
| 325000 | 325000000003 | 41100183266 | `9ab16c4ba44e383b5e30005cd85592a7` | `866c999a27428be94c809066a765dfb5` | 19613 |
| 350000 | 350000000003 | 44593488874 | `7b2018f01c7cc6286fa76524be850511` | `ad4f2f3a1ffc6b244b21eb879921e31e` | 30431 |
| 375000 | 375000000003 | 48086031361 | `e7a54569d24b05c463fa2f70847f172c` | `c061540bbd5402fa31aa752215d38a5f` | 25065 |
| 400000 | 400000000003 | 51604741404 | `3593cf5a53327ef3166e5215136dc820` | `96b7c50730ada9fa6d9655efc3c17004` | 19783 |
| 425000 | 425000000003 | 55137105800 | `329c28bce81a3bb0e28db27fb1fa5dbd` | `6cce07ad78a410b9ea286be303c89287` | 32768 |
| 450000 | 450000000003 | 58657276151 | `f7e037afa0708f2214eefcdb59ae93c7` | `73d5f2e4b23980b3e76f8996750429c9` | 28614 |
| 460000 | 460000000003 | 60090473101 | `0166cdcb45fffc7195b36956aecf00b3` | `55a79df84e8bfb27c90d038007031197` | 11060 |
| 470000 | 470000000003 | 61533341600 | `037f80d60e277b9e8f1005225ca2eb44` | `c07a1379a0b663b9e79a1a5efb6e20ac` | 14039 |
| 480000 | 480000000003 | 62960799299 | `fa3de246bffdfd703d88e0fda62185db` | `4440ba339f12f0984b4c1f25c88d65a3` | 17394 |
| 490000 | 490000000003 | 64371724374 | `3e01c422fe400246539e7a88f23c9b77` | `52a926ca0a6c358d79f598fa8d4df7ab` | 16844 |
| 500000 | 500000000003 | 65772716505 | `d07877a3c0d10bfb0b6d6a2c1b8f1b2c` | `416fe3fa069d3ee47e48ab0a7cc14708` | 16272 |
| 510000 | 510000000003 | 67189666475 | `f19abc74cfd7b3d65e6546153504ee6f` | `b9e779c4aa3e99947deab7de4410808b` | 23533 |
