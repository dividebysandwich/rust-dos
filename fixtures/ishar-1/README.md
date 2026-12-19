# Ishar: Legend of the Fortress (1992, GOG)

## Release and setup

GOG release `1.01 GOG v2` (product `1207662343`).

- `--arg installed=DIR` is the folder holding `ISHAR1/` (the DOS game
  files only, no DOSBox). `files.json` checks XXH3-128 hashes of
  `ISHAR1/START.EXE` and `ISHAR1/START.STP`. The runner copies it with
  an overlay so the original stays unchanged.

`dos.conf` uses SVGA, 486, 16 MB, SB16 (`220/7/1/5`), and launches
`ISHAR1\START.EXE`.

## Scene: start

    python fixtures/run.py fixtures/ishar-1/start.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --no-state-cache --arg installed=DIR

- **What it runs:** `START.EXE` at 3000 cycles from
  `1992-06-01 12:00:00` with `click_settle_ms: 50`. It skips the
  Silmarils logo (20 s) and title/credits (48 s) with Enter, waits for
  the static language menu (`lang`), presses numpad `1` (`kp1`) for
  English, and enters Pragonia gameplay (`game`).
- **Answers:** `video.mode`, `video.width`, `video.height` and
  `activity.frames_drawn` from `/api/status`, plus `audio_peak`.
- **Limits:** the logo and title Enter presses use fixed times because
  both screens take Enter at any time to skip ahead. Combat and
  saving/loading are not reached.

### Results

Build: `47f4728ec` (`--version` reports `46c2dcdff-dirty`, identical
source tree to `origin/main` `437beb072`; binary MD5
`fcf0efb242d9e3a1ccfe1e6c1e7cfcca`, runner
`41e6932ad4990d50a181c334e4d900ca`). Run from power-on without the state
cache on Windows (2026-12-19). Picture, named answers and binary
hashes below are MD5 (as `result.json` saves them).

Waits: `lang` (`wait_frame` `367372c5585cfe1fa733a297`) met at
52540 ms (4460 ms waited).

| Stop | Emulated time (ns) | Instructions | Picture (MD5) | Named answers (MD5) | Audio peak |
|---|---|---|---|---|---|
| 20000 ms (`logo.png`) | 20000000083 | 51634455 | `3188d5fff81d34af29cdfe8e31279a3d` | `81adf5d6719351e66e41dcd3142f3c97` | 32768 |
| 48000 ms (`title.png`) | 48000000083 | 126433565 | `bad37c52d0c269e41ea35f82a734edf9` | `45123a116194f51dd59462c829580e5d` | 22209 |
| `lang` + 500 ms (`lang.png`) | 53040000083 | 140629812 | `a2e102f4d77bc54cd69995c0f0400b60` | `a7784dd16e600cbd71d0672878fae54a` | 4766 |
| `lang` + 18500 ms (`game.png`) | 71040000083 | 191246597 | `2e13f9c9621f30facce9079e86f29589` | `51d928972a1c51d5e66e9aae36387f9e` | 16136 |
