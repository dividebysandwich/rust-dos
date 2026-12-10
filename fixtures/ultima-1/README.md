# Ultima I - The First Age of Darkness

## Release and setup

Origin's 1986 version for DOS, as unpacked: `ULTIMA.EXE` and its data
files. The release's version is unknown. `files.json` has the XXH3-128
of each file.

- `--arg game=DIR` is the folder with the release's files, which is C:.
  Nothing is installed.

## Scene: new-game

    python fixtures/run.py fixtures/ultima-1/new-game.plan.json \
        --setup ega --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `ULTIMA.EXE` from `[autoexec]`. The plan makes a
  character named abc (`attributes` to `save`), continues the game with
  it (`characters`), walks two steps north (`game`, `game-moved`), shows
  the inventory (`stats`) and goes back to the map (`end`) at 101 s.
- **Setup:** `ega.conf`. C: has an overlay, where the game saves the
  character. 3000 cycles.
- **What it reaches:** INT 10h's teletype output (AH=0Eh) in mode 0Dh, for all
  its text (`video::pixels::draw_char`).

## Results

The pictures' XXH3-128 by build: main at 09381f1a7 and #3517's branch at
33374c4a6. The pictures are the same.
The branch's lower instruction counts are the time its port writes take
after each character.

| Stop | Instructions, main | Instructions, branch | Picture, main | Picture, branch |
|---|---|---|---|---|
| `logo` | 23860818 | 23859394 | `21c4352496fb1b309beaf662c172ed4e` | the same |
| `menu` | 35669438 | 35666134 | `fb6a94e642fda14e141b9cd21aef288b` | the same |
| `attributes` | 47620518 | 47614606 | `3c69251dba5f9f92ddb9a25704bd8c73` | the same |
| `distributed` | 119618209 | 119611041 | `70859358e6e58d10debcf58008776825` | the same |
| `race` | 131572188 | 131564620 | `8299479ac3882296b9c6d4c2be74a59a` | the same |
| `name` | 158480261 | 158471557 | `1c0f64c6417c80f54d29d99ee7b25961` | the same |
| `save` | 179412882 | 179403914 | `9ad050ced6c8cc4945edb8c51f8fe565` | the same |
| `menu-again` | 197311537 | 197301617 | `222279a25e3c3384e315e21798147873` | the same |
| `characters` | 227194413 | 227183461 | `37cd2e3187ba1966784fbd8beaa4035f` | the same |
| `game` | 268972346 | 268960842 | `1d3c90bd53e37a6610f09b5c424fcf73` | the same |
| `game-moved` | 280907706 | 280896058 | `2938d6b19a5ec1009cbfd85c653edeae` | the same |
| `stats` | 292861839 | 292848167 | `b4ae050ad3e2972431482f3f7ff36960` | the same |
| `end` | 301814052 | 301800364 | `af1f1710ab3f605131022d230092a8e0` | the same |
