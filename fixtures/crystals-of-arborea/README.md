# Crystals of Arborea (1990, GOG)

## Release and setup

GOG release `1.0 GOG v2` (product `1207662333`).

- `--arg installed=DIR` is the folder holding `CRYSTALS/` (the DOS game
  files only, no DOSBox). `files.json` checks XXH3-128 hashes of
  `CRYSTALS/START.EXE` and `CRYSTALS/START2.EXE`. The runner copies it
  with an overlay so the original stays unchanged.

`dos.conf` uses default SVGA, 486, 16 MB and launches
`CRYSTALS\START.EXE`.

## Scene: start

    python fixtures/run.py fixtures/crystals-of-arborea/start.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --no-state-cache --arg installed=DIR

- **What it runs:** `START.EXE` at 3000 cycles from
  `1990-06-01 12:00:00` with `click_settle_ms: 50`. It waits for `VGA`
  text on the CGA/VGA prompt (`setup`), presses F2 for VGA (EGA
  320x200 16-color mode 0Dh), skips the logo and island crystal screen
  with Space, waits for the static authors dialog (`credits`), clicks
  (320, 200) to dismiss it, waits for the party overview (`party`),
  clicks the 3D button at (345, 165), and finishes in the 3D forest
  view (`view3d`).
- **Answers:** `video.mode`, `video.width`, `video.height` and
  `activity.frames_drawn` from `/api/status`, plus `audio_peak`.
- **Limits:** the logo and crystal-screen Space presses are timed
  relative to the `setup` wait because both screens take Space at any
  time to skip ahead. Combat and saving/loading are not reached.

### Results

Build: `47f4728ec` (`--version` reports `46c2dcdff-dirty`, identical
source tree to `origin/main` `437beb072`; binary MD5
`fcf0efb242d9e3a1ccfe1e6c1e7cfcca`, runner
`41e6932ad4990d50a181c334e4d900ca`). Run from power-on without the state
cache on Windows (2026-12-19). Picture, named answers and binary
hashes below are MD5 (as `result.json` saves them).

Waits: `setup` (`wait_text` `"VGA"`) met at 2010 ms (0 ms waited);
`credits` (`wait_frame` `635e0dc545104695f61cbad5`) met at 28530 ms
(11440 ms waited); `party` (`wait_frame` `3ef16d7ac139455efa930318`)
met at 29250 ms (20 ms waited).

| Stop | Emulated time (ns) | Instructions | Picture (MD5) | Named answers (MD5) | Audio peak |
|---|---|---|---|---|---|
| 2000 ms (wait start) | 2000000083 | 5995331 | - | `72a2ec952be01fb8136cd7796115aad6` | 0 |
| `setup` + 1000 ms (`setup.png`) | 3010000083 | 9025295 | `777cf1461151f0bea502fdbcb273c139` | `a5635b1ad7a128420cec782d9f5df96a` | 0 |
| `setup` + 9000 ms (`logo.png`) | 11010000083 | 29729658 | `3cc44f169af1fae431c65a273a5a4e04` | `d2a80ea36f1c8fe1fe673b3fcb3817ae` | 1 |
| `setup` + 15000 ms (`title.png`) | 17010000083 | 46958495 | `391fcbb834314d46801aee26b355e1d2` | `a2f3a18ed5ff9eb2c5638ecba8cfef6f` | 0 |
| `credits` + 500 ms (`credits.png`) | 29030000083 | 80846221 | `3e3fbc9fd56d169ce96c499b9847b68b` | `5dde74830eb08e3ef523392709ca8079` | 0 |
| `party` + 500 ms (`party.png`) | 29750000083 | 82916048 | `bafcc6a8dbd2600a38e145ee5fd04cb4` | `a3dfb6191249a927d9955dd0b065ce2e` | 0 |
| `party` + 5500 ms (`view3d.png`) | 34750000083 | 97207559 | `df772249fd2713270d9b0b18b8e5a535` | `9527cc5b1212031fd601689f128fb4e3` | 0 |
