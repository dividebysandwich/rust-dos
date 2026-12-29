# Warlords II Deluxe

## Release and setup

The 1995 release, its files unpacked and its sound set up for a Sound
Blaster 16. `files.json` has the hashes of the programs that run.

- `--arg game=DIR` is the game's folder, which is C: and has an overlay.
- `gus.conf` has a Sound Blaster 16 and an UltraSound, and loads the
  game's two resident drivers high before `W2`.

## Scene: drivers-high

    python fixtures/run.py \
        fixtures/warlords-2/drivers-high.plan.json \
        --setup gus --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `LH ULTRAMID` (the UltraSound's MIDI driver) and
  `LH MULTIP` (the game's own), then `MEM`, whose figures are in the
  picture `memory`. A key starts the game: its menu (`menu`), the choice
  of players (`players`) and the first turn (`turn-1`).
- **What it reaches:** resident programs loaded into upper memory, the
  blocks they keep, and a game that then takes conventional memory.
- **Setup:** `gus.conf`, 30000 cycles.
