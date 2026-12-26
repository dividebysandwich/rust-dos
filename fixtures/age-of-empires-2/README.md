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
