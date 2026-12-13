# Polaris SnoCross

## Release and setup

The US release on CD (2000), installed from the CD with its own setup,
with the DirectX 8.0 that the CD offers. `files.json` gives the XXH3-128
of `SnoCross.exe`, of `Storage.bin` (the options and profiles the game
saves, here with races at 800x600), of the install's `REGISTRY.REG`,
and of the disc image's sheet and track.

- `--arg game=DIR` is the install: C: in the machine, with `Program
  Files` and `REGISTRY.REG` in it.
- `--arg disc=FILE` is the disc image, a CUE sheet with its track beside
  it, which is D:.

## Scene: race

    python fixtures/run.py \
        fixtures/polaris-snocross/race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SNOCROSS.EXE` from power-on. The main menu is up
  by 11 s. Up twice and Enter at 13 s start Instant Action, which loads
  a race on Mount Revelstoke; the race runs from about 30 s. Escape at
  45 s opens the pause menu, five Downs and Enter at 53 s pick Quit
  Race, and Up and Enter at 56 s answer Yes. The game loads the main
  menu again by 80 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3`, `pentium_ii`, 128 MB, the install as C: with an
  overlay. 80000 cycles, from 2000-11-01 12:00:00, with `audio_peak`.
  Keys are held for 120 ms: the game polls DirectInput and misses
  shorter presses.
- **What it reaches:** the game's loads look for textures by trying
  names a folder doesn't have, thousands of them, through
  `FindFirstFileA` and file opens. `/api/stats` counts the host's file
  stats and folder listings in `host_files.stats` and
  `host_files.listings`, which the plan records at every stop. The race
  draws through Direct3D on the Voodoo3.

### Results

Build: perf/find-first-file-misses at ff2f5a2c1 (XXH3-128 of the program
`87cf349c7f89fa30a4ee8604bc62b8d5`), with the runner at 9bf9cf610. One
run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 11000 | 11000000000 | 781579346 | `9585097f522acea71c0b0348b75a88a6` | `4ffef821908ad7ba6ab87aa21f046106` | 19640 |
| 12000 | 12000000000 | 861399535 | none | `007007154d1112730c51663e72e6d0f6` | 27250 |
| 13000 | 13000000000 | 941199635 | `bed8c55978f971e71cbf4a26826a144b` | `6055d0150b87224590a795b9fc2e803e` | 25513 |
| 40000 | 40000000000 | 3096234158 | `6e07c5fa1a8f45e6a7a474c3fa68d234` | `181bbe6f4b2237349cb9a796a018a3e1` | 32768 |
| 45000 | 45000000000 | 3496031456 | `9d64b920313e174420bdde921d01347f` | `62b8f7f047ee61423245ca4935692e06` | 32768 |
| 48000 | 48000000000 | 3735983123 | none | `45529ca9e3fa5ddd5379ee5d7d1c2c8d` | 21776 |
| 49000 | 49000000000 | 3815966903 | none | `5a1f7b9bf924c0250feaa9c15c824b6a` | 21145 |
| 50000 | 50000000000 | 3895950727 | none | `1b1ee96d1c2653b8943b81e27ba4f3c7` | 28352 |
| 51000 | 51000000000 | 3975934130 | none | `57a688435cd82a912de295bc4a57f0c4` | 22106 |
| 52000 | 52000000000 | 4055917939 | none | `a4ffdbda7fef9668f8656d8bb712101f` | 27979 |
| 53000 | 53000000000 | 4135901763 | `c4ffb7368e4c17c1f8ee4153471bf00d` | `245b82ec24141c5b6a9f0ca805194617` | 24957 |
| 55000 | 55000000000 | 4295869755 | none | `869ea49b8dff111a09382d182d594791` | 28469 |
| 56000 | 56000000000 | 4375853579 | `2de52c9c6c1ea62c5d7af7ce64288a52` | `5f940e20fb5d691ca778d80c5e51c9d5` | 25919 |
| 60000 | 60000000000 | 4689663145 | `0ec8cd71557be4d0588fca308d97ea79` | `9530a48fd9cfc6b42ccd13156a494bec` | 25797 |
| 70000 | 70000000000 | 5487865244 | `ecb4fdd92fc29e5107c3c9448cbcd165` | `6cd85794416f4ea8160f1f9ea78592ef` | 19640 |
| 80000 | 80000000000 | 6286066953 | `1f671ddb62bcd29bbaf361484f7ee1e9` | `c024e7107fe41ed7ede024c02cee4263` | 19640 |
| 90000 | 90000000000 | 7084269997 | `5ca43768c72bf626b83cae61f6804f7b` | `f9740eed020fa487ed5a4ba7dd502fac` | 19640 |

Main at d9a4b5337 (`bf7a5a52a0e80e28f77d2c51a536073c`) gives the same
instructions, pictures and audio peaks at every stop. Its host file
counts are higher: at 90 s, 274,941 stats and 14,318 listings, where
the branch has 156,437 and 1,273.
