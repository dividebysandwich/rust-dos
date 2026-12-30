# Soldier of Fortune: Platinum Edition

## Release and setup

GOG's Platinum Edition, 1.07f, without GOG's own files. `files.json` has
the XXH3-128 of the program and its libraries.

- `--arg game=DIR` is C: in the machine: the game's folder as `SOF`, and
  the install's registry as `REGISTRY.REG`, with `C:\SOF` as `Path`
  under `HKEY_CURRENT_USER\Software\Raven Software\SoF`.
- `SOF\USER\CONFIG.CFG` is one that the game wrote in an earlier session,
  at 800x600. `files.json` doesn't check it, so another one can give other
  results.

## Scene: nyc1-shots

    python fixtures/run.py fixtures/soldier-of-fortune/nyc1-shots.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SOF.EXE +set console 1 +map nyc1`, the first level.
  From 35 s on the player fires the shotgun in three bursts, turns left to
  a wall and walks up to it.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software, `pentium_ii`, 128 MB. 200000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the yard at the level's start, and from 49 s the
  holes that the shots left in the wall. The game draws through the built-in
  OPENGL32 with `glPolygonOffset(-0.1, -0.1)` and `glPolygonOffset(-2, -2)`.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: ad37ac10b (#5709). One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 35000 | 35000000000 | 4529254985 | `612dcbd345e235883faba83525e253eb` | `526f915b5feab7f23a2c0a3657f2e71d` |
| 38000 | 38000000000 | 4897118664 | `0923af89d95aa8e8d69acc2fd1a60361` | `469401799c0f40f40420cb0849c97cbe` |
| 41000 | 41000000005 | 5223413277 | `ec32e0b7c08e478d70404519cce77933` | `056e9c15d79e0552831de5973b0bd780` |
| 45000 | 45000000000 | 5646206654 | `338e7c97be6a57b37049a1a71b172d41` | `5ed20f648f32cd77f6c961b0ebdeeb5c` |
| 49000 | 49000000000 | 6077939073 | `873ea2a4fde35c2389ea8010c3e15d97` | `1ed7b0d2e11ad22f5edb94e46de25ba9` |
| 52000 | 52000000000 | 6392517778 | `1179cff2a9f1b86fa1f6de6713e09be5` | `bb752a46c65075671cf0c24378131ecc` |
| 55000 | 55000000000 | 6679516271 | `227ffc05a5b43a9b52897fe6c49912ba` | `c8463ab6290243a034c6abf1f1801951` |
