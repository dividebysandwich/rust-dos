# Ishar 2: Messengers of Doom (1993, GOG)

## Release and setup

GOG release `1.00 GOG v2` (product `1207662353`).

- `--arg installed=DIR` is the folder holding `ISHAR2/` (the DOS game
  files only, no DOSBox). `files.json` checks XXH3-128 hashes of
  `ISHAR2/START.EXE` and `ISHAR2/START.STP`. The runner copies it with
  an overlay so the original stays unchanged.

`dos.conf` uses SVGA, 486, 16 MB, SB16 (`220/7/1/5`), and launches
`ISHAR2\START.EXE`.

## Scene: start

    python fixtures/run.py fixtures/ishar-2/start.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --no-state-cache --arg installed=DIR

- **What it runs:** `START.EXE` at 3000 cycles from
  `1993-06-01 12:00:00` with `click_settle_ms: 50`. It waits for the
  static language menu (`lang`), presses numpad `1` (`kp1`) for
  English, skips the Silmarils logo with Enter, waits for the static
  music menu (`music`), presses numpad `1` (`kp1`) for ON, and enters
  Irvan's Island gameplay (`game`).
- **Answers:** `video.mode`, `video.width`, `video.height` and
  `activity.frames_drawn` from `/api/status`, plus `audio_peak`.
- **Limits:** the logo Enter press is timed relative to the `lang`
  wait because the logo takes Enter at any time to skip ahead. Combat
  and saving/loading are not reached.

### Results

Build: `47f4728ec` (`--version` reports `46c2dcdff-dirty`, identical
source tree to `origin/main` `437beb072`; binary MD5
`fcf0efb242d9e3a1ccfe1e6c1e7cfcca`, runner
`41e6932ad4990d50a181c334e4d900ca`). Run from power-on without the state
cache on Windows (2026-12-19). Picture, named answers and binary
hashes below are MD5 (as `result.json` saves them).

Waits: `lang` (`wait_frame` `6f45722759c9b582fa7e83aa`) met at
10490 ms (8480 ms waited); `music` (`wait_frame`
`aadaf49917272a60e32ad376`) met at 19550 ms (480 ms waited).

| Stop | Emulated time (ns) | Instructions | Picture (MD5) | Named answers (MD5) | Audio peak |
|---|---|---|---|---|---|
| 2000 ms (wait start) | 2000000083 | 3419405 | - | `1146c01076aeb3c7d1894d5b2b62cbe1` | 0 |
| `lang` + 500 ms (`lang.png`) | 10990000083 | 26168469 | `fe9d5878023a442a5526238a99b5d6a8` | `6900ecfda60db4220d4334a0cd2beb77` | 32768 |
| `lang` + 8500 ms (`logo.png`) | 18990000083 | 48486701 | `ca07c71f3ea68dd3e869d24f67672b79` | `363a3d85d8428acf83c3a773e84837c9` | 1 |
| `music` + 500 ms (`music.png`) | 20050000083 | 51450221 | `da021a697f6789829684365858a340fa` | `15e110303c155f143b041bc1fb01c5ac` | 0 |
| `music` + 12500 ms (`game.png`) | 32050000083 | 85131610 | `dfb02bb36e50b06ca4fcd6902c09aef9` | `93c2e9167b54c77d4efc3a776ad2770f` | 203 |
