# Ishar 3: The Seven Gates of Infinity (1994, GOG)

## Release and setup

GOG release `1.00 GOG v2` (product `1207662363`).

- `--arg installed=DIR` is the folder holding `ISHAR3/` (the DOS game
  files only, no DOSBox). `START.STP` is the GOG default
  (`RBVVSBP1J0M1KQ`, Sound Blaster). `files.json` checks XXH3-128
  hashes of `ISHAR3/START.EXE`, `ISHAR3/START.STP` and `ISHAR3/S.TST`.
  The runner copies it with an overlay so the original stays unchanged.

`dos.conf` uses SVGA, 486, 16 MB, the default `hard_disk_speed`
(`maximum`, handled by `ishar3-disk-speed-div-zero`, merged in #4653),
and `sbtype=sb16` at `220`, IRQ 5, DMA 1, HDMA 5 with `gus=false` to
match GOG's bundled Sound Blaster configuration (`BLASTER=A220 I5 D1
H5 T6`).

## Scene: start

    python fixtures/run.py fixtures/ishar-3/start.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --no-state-cache --arg installed=DIR

- **What it runs:** `START.EXE` at 20000 cycles from
  `1994-06-01 12:00:00` with `click_settle_ms: 50`. At 14 s it clicks
  the UK flag (210, 275) on the animated four-flag language screen,
  captures the spinning Silmarils logo (22 s), skips both parts of the
  dragon FMV intro with clicks at (320, 200) (29 s and 38 s), waits for
  the static title menu (`menu`), clicks Start game (320, 332), and
  enters the Koren-Bahni opening street (`game`).
- **Answers:** `video.mode`, `video.width`, `video.height` and
  `activity.frames_drawn` from `/api/status`, plus `audio_peak`.
- **Limits:** the waving flag screen and both dragon FMV skip clicks
  use fixed times because they animate continuously and accept clicks
  at any time. Combat and saving/loading are not reached. On builds
  before #4653 (`437beb072`), default `hard_disk_speed=maximum` exits
  with `#DE at 002B:00003181` (exit code 1, #4648).

### Results

Build: `47f4728ec` (`--version` reports `46c2dcdff-dirty`, identical
source tree to `origin/main` `437beb072`; binary MD5
`fcf0efb242d9e3a1ccfe1e6c1e7cfcca`, runner
`41e6932ad4990d50a181c334e4d900ca`). Run from power-on without the state
cache on Windows (2026-12-19). Picture, named answers and binary
hashes below are MD5 (as `result.json` saves them).

Waits: `menu` (`wait_frame` `c0b567dfc8ba37da4e00c58c`) met at
41540 ms (3330 ms waited).

| Stop | Emulated time (ns) | Instructions | Picture (MD5) | Named answers (MD5) | Audio peak |
|---|---|---|---|---|---|
| 14000 ms (`flags.png`) | 14000000000 | 212548823 | `3a328577739ffd288abb64bd0e99b19e` | `110cdbe73ae022c0cfd7b81d42dffa19` | 0 |
| 22000 ms (`logo.png`) | 22000000000 | 368188782 | `f67875d799ee6abcd662641832bf7e13` | `8d40ffdfc4338c372c3f28f3defaded5` | 3475 |
| 29000 ms (`intro.png`) | 29000000000 | 501212626 | `7efe45ee5bb1b9356eccd0ca09ec886c` | `b685fb29d9567bb875795592e81c424a` | 3804 |
| 38000 ms (`intro2.png`) | 38000000000 | 674284304 | `36f6b23d51aca6d0d8723f358ed4c720` | `c53a02cf77a33a3a4a05017353351c49` | 1755 |
| `menu` + 500 ms (`menu.png`) | 42040000000 | 754142239 | `e520a6376c152832e0afb91625c23d77` | `003b99183a0614a4182c8730bcc1b335` | 1772 |
| `menu` + 8500 ms (`game.png`) | 50040000000 | 908528743 | `d63d84b152e4f4f8cb8f43211a2025ff` | `f9ec8a6d9a4f883764caccdc1cb37225` | 1525 |
