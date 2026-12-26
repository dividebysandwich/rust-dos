# Diablo

## Release and setup

The 2000 rerelease on CD, installed. The version of `Diablo.exe` wasn't
confirmed. `files.json` gives the XXH3-128 of the installed program,
its libraries, `diablo.ini`, `patch_rt.mpq` and `REGISTRY.REG`, and of
the disc image's sheet and track.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `DIABLO` and the install's `REGISTRY.REG` in it. No
  hero is saved there: the plan makes one.
- `--arg disc=FILE` is the disc image, a CUE sheet with its track beside
  it, which is D:. The game reads `DIABDAT.MPQ` from it.

## Scene: tristram

    python fixtures/run.py \
        fixtures/diablo/tristram.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DIABLO.EXE` from power-on. Escape at 15, 20 and
  25 s skips the two opening films and the title, Enter at 28 s picks
  Single Player, Enter at 31 s the Warrior, and at 33 s the plan types
  the made-up name `Tester` and Enter, which starts a new game in
  Tristram. Clicks at 45, 50 and 55 s walk the hero about the town. The
  stops with pictures are from 25 to 75 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3` (checked at every stop by `video.adapter`),
  `pentium_ii`, 64 MB, the install as C: with an overlay. 200000
  cycles, from 1997-01-01 12:00:00, with `audio_peak`.
- **What it reaches:** the game's sound through DirectSound, the town's
  music and the hero's steps, mixed with the PC speaker silent. The
  mixer takes the speaker's level in over eighths of each frame while
  another source plays (`Bus::audio_catch_up`); `/api/stats` counts
  them in `audio.speaker_parts` and `audio.speaker_parts_held`.
- **Its plan has no waits:** the built-in Windows sets 640x480 at once,
  the game's screens all animate, and a `wait_address` at the program's
  entry wasn't met within 30 s. The stops come at fixed times, which
  suits builds that don't change the game's timing, such as changes to
  the mixer. A build that does change it can send the keys before the
  game takes them: look at the pictures.
- **The sound:** `fixtures/sound_capture.py` plays the plan as run.py
  does and keeps every frame the mixer made, from the startup pause to
  the last stop, and its `--compare` compares two such runs.

### Results

Build: perf/audio-silent-speaker-gus at 188a4469 (XXH3-128 of the program
`bec757a24f867457ece5ddb580907f6f`), with the runner at 813677de. One
run from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000000 | 2991935534 | none | `4f02a6c55b91d47c5d72715b3674a681` | 29018 |
| 20000 | 20000000000 | 3988570462 | none | `19e01d4fb5b2f52227965b8484ada358` | 28349 |
| 25000 | 25000000000 | 4987892421 | `a458d4709d69aab95d200fb73c97e89c` | `4bd78b51b788710ac28f09f2303afacb` | 1703 |
| 28000 | 28000000000 | 5585251934 | `385bf9fcc81ba9472c5c10a5a8eebc86` | `62ef2edf6045e273696531c121bf49a7` | 2363 |
| 31000 | 31000000000 | 6184948635 | `6d4f06edfba6a0abd3ffc90c9f9ca70b` | `8e6fc40252b0d9bc8efcd7e514f8285e` | 20176 |
| 33000 | 33000000000 | 6584925017 | `a05ea453b49f610cab6497eff8a1b14f` | `9a4dac8effeb29840e653ce89cdbc39e` | 19853 |
| 45000 | 45000000000 | 8636912976 | `e1e70bdc4897048d281cd5450daf166e` | `86bf6ab99cfded1340e0b2beea16450c` | 19841 |
| 50000 | 50000000000 | 9630312205 | `a8a2c2792987eb30a22294d619d0948d` | `dbe5d214e5ed5ddabb95374e3a116362` | 14447 |
| 55000 | 55000000000 | 10623711434 | `0ffe34324c3e95670e98e09f5b8d5366` | `efb9769e2fa2ac762864d8283543e677` | 18497 |
| 60000 | 60000000000 | 11617110663 | `7e41a2b24212156e1b13f60977177f36` | `a539a6cc98ea65e856398c7ac98c31c4` | 16968 |
| 65000 | 65000000000 | 12610509892 | `827f2095e6181544b49ce309667aa775` | `ff9986a9f5ad5923f2f6665579c692e7` | 14926 |
| 70000 | 70000000000 | 13603909121 | `f58757587743d06e6c5b9e98859d41e9` | `9aa79fa3f7b77fa24a143c55b36e1a20` | 16803 |
| 75000 | 75000000000 | 14597308350 | `ccf541ecbf493db46fdaa20502d8bf0b` | `de0af25083daff7f25264f5b5254cc8f` | 10508 |

The sound: 3,307,499 frames, all those mixed,
`f5c02716f1268e0b3629e283121dd11c`, peak 29018. At 75 s,
`audio.speaker_parts` is 68,450 and `audio.speaker_parts_held`
22,345,684.

Main at 77c2c456 (`dab30d27f5372f14d078c795b1a19029`), which builds the
same program as main at b46a109d, gives the same results and the same
sound, in two runs.
