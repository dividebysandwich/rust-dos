# Messiah, the last public demo

## Release and setup

Shiny's demo of 6 June 2000 (`messiahdemo.exe`, 104,219,648 bytes, SHA-1
`4b03de968e89c68ed2f34f856cc2190a63f9836b`), installed by its own setup on
the emulator's built-in Windows 98 SE into
`C:\Program Files\Shiny\Messiah Demo`. Two earlier demos, the
Compatibility Tests of November 1999, weren't tried. `files.json` has the
XXH3-128 of the demo's two programs and its settings.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg cd2=FILE` is D:, the CUE sheet of the full game's audio disc that
  [Messiah's README](../messiah/README.md) describes. The demo has no
  music of its own and plays the full game's disc.

## Scene: first-level

    python fixtures/run.py fixtures/messiah-demo/first-level.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg cd2=FILE

- **What it runs:** the demo from its start to the menu, which has no
  films before it, a new game, and the first level with the player's steps
  and shots, until the level's music has ended once.
- **Setups:** `toadforce.conf` runs `MESSIAHD3D.EXE` with a ToadForce and
  `voodoo3.conf` runs `MESSIAHGLIDE3X.EXE` with a Voodoo3, both drawn in
  software, on the built-in Windows 98 SE, `pentium_iii`, 128 MB, with the
  game fixes `messiah-music-loop` and `messiah-stereo`.
  `toadforce-shipped.conf` and `voodoo3-shipped.conf` are the same with
  `game_fixes=none`. 200000 cycles, from 2000-06-01 12:00:00.
- **What it reaches:** the CD's track 1 in the level (`mciSendCommand` with
  MCI_PLAY and MCI_NOTIFY), voices and effects through DirectSound, and
  Direct3D or Glide 3.
- **What to look for:** at the last stop the CD audio in the answer to
  `/api/status`. With the fixes, track 1 plays from its start again.
  Without them the CD has stopped. The log names each fix and the build it
  found as the program loads.
- **Limits:** the level is waited for by the address of its first
  MCI_PLAY, which is the same in both programs. The keys in the menus are
  at fixed times.
- **Stereo:** the scene's results don't show it. To see it, set
  `cdaudio=0` under `[mixer]` in a copy of the setup, which leaves only
  DirectSound's sound, and record `/ws/audio` during the run: without the
  fix the left and the right channel are the same in every sample.

### Results

Build ce42e7794 (#5819), from power-on. A program draws the same pictures with
and without the fixes.

`toadforce`: at the last stop the CD plays track 1, at 00:39:38.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000005 | 162980505 | `fd6025ac177bf2c0aabaab2e1072b3eb` | `68e07f7c10069ed1ed842394701112c6` | 17314 |
| 22400 | 22400000005 | 187658980 | `8b4974ade84a45b31b5019f1b68d6f08` | `ac2d9ce71512e82b91b643330ef20ece` | 22937 |
| 24800 | 24800000005 | 211872629 | `f3f6eb3be0c3304038ed0f9aee12b209` | `37ac9cf079c1cefb9090bb7ab14dfec5` | 16873 |
| level+5000 | 61350000000 | 7100648322 | `6dc7e756a74317db788e2a61a119088d` | `21650b05eefd54eadbb958514baa602d` | 22937 |
| level+20000 | 76350000000 | 10010935345 | `800091663e0b0530d0ea5d1ed98e7083` | `94d5b956e5c810f4b2908aed3dc25df1` | 16119 |
| level+64500 | 120850000000 | 18641179839 | `9a234033869814fa22f06741c2b0d767` | `3ad75ff373c236b397d8e561c3266419` | 17639 |
| level+195000 | 251350000000 | 44076569321 | `a95e3951bffef48455aa9af2980d67e4` | `34ead4761fe53771ca564f513357b9ce` | 25857 |
| level+210000 | 266350000000 | 46999765098 | `a46666d367df6fbae4167603c755a869` | `3ea0aa772eb6bc0cd4eb5ab3ee7b74fb` | 25426 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| level | wait_address | 56350000000 | 6156690245 | 31040 |

`toadforce-shipped`: at the last stop the CD has stopped at 02:54:36.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000005 | 162980360 | `fd6025ac177bf2c0aabaab2e1072b3eb` | `c890f7706d119b9a4d3e6777b011b497` | 16474 |
| 22400 | 22400000005 | 187658835 | `8b4974ade84a45b31b5019f1b68d6f08` | `5c70ab053cc5dfa6c8833e29df512eea` | 20248 |
| 24800 | 24800000005 | 211872484 | `f3f6eb3be0c3304038ed0f9aee12b209` | `ffed5291097f8eb5d2c7e76bc4418d09` | 15549 |
| level+5000 | 61350000000 | 7100646811 | `6dc7e756a74317db788e2a61a119088d` | `e80cea49d96c31523e2570ef8e6de320` | 22937 |
| level+20000 | 76350000000 | 10010933834 | `800091663e0b0530d0ea5d1ed98e7083` | `06ce95f00716b90d7f2afe9c6b1a4853` | 14811 |
| level+64500 | 120850000000 | 18641178328 | `9a234033869814fa22f06741c2b0d767` | `6831f3e12917c8d03836c8ab2015cf88` | 16745 |
| level+195000 | 251350000000 | 44076567810 | `a95e3951bffef48455aa9af2980d67e4` | `5003f3830814dde09224b05e525f9e5c` | 25267 |
| level+210000 | 266350000000 | 46999763587 | `a46666d367df6fbae4167603c755a869` | `ffd3be1de0760a4c49235fa1b27f732e` | 22567 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| level | wait_address | 56350000000 | 6156690100 | 31040 |

`voodoo3`: at the last stop the CD plays track 1, at 00:39:36.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20001086930 | 133463321 | `5062271692c5443a1cfcab00175f457f` | `f97f8752cebbc6891642387056a03569` | 18039 |
| 22400 | 22403352465 | 146514417 | `bca5e914694506213972431238d7a86c` | `efc1e3ecfbe43088231aaace851fe21a` | 19829 |
| 24800 | 24805618005 | 159104609 | `3ae8740459181bbd05d76e706f137260` | `1332088c6612be137dc5761937991d5d` | 22936 |
| level+5000 | 61460000000 | 5848031611 | `a4858e0e27a7482a81d2f9130d6c6f62` | `8c138f63600583f38f99e8b09abaa09b` | 22937 |
| level+20000 | 76471010210 | 7669783345 | `46f4964d1ad5c365130fc6079b34a416` | `43329ce5791a7cbd425241ddfaf7f13c` | 15721 |
| level+64500 | 120962971200 | 13366823249 | `c517239cc8633a7067674202f93d8628` | `a2ded7fa8a8e135028c1a875737a239d` | 18692 |
| level+195000 | 251460000000 | 29442948594 | `a17f79bee8058daf5b3c70bd121df3ce` | `8732cdcfc50f855a68cd4202cb1642c3` | 26616 |
| level+210000 | 266460000000 | 31278615680 | `db416452042c5d295f76300edaa5e474` | `7f0f97534ec8659b8cade66d77a3ce8e` | 25212 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| level | wait_address | 56460000000 | 5128063415 | 31090 |

`voodoo3-shipped`: at the last stop the CD has stopped at 02:54:36.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20001086930 | 133463179 | `5062271692c5443a1cfcab00175f457f` | `2ac5637b258b5eac0093475f8c78b699` | 16754 |
| 22400 | 22403352465 | 146514275 | `bca5e914694506213972431238d7a86c` | `54d207efbf8b8d9435de5e482866b383` | 16919 |
| 24800 | 24805618005 | 159104467 | `3ae8740459181bbd05d76e706f137260` | `33be41f2df4961ef279e7ce27b2217eb` | 22379 |
| level+5000 | 61460000000 | 5848031447 | `a4858e0e27a7482a81d2f9130d6c6f62` | `e76ffb7fe8eaed51d8a1d8e524e7a18a` | 22937 |
| level+20000 | 76471010210 | 7669783181 | `46f4964d1ad5c365130fc6079b34a416` | `c9a2db0984266fb8dfe04488d9f97620` | 14543 |
| level+64500 | 120962971200 | 13366823085 | `c517239cc8633a7067674202f93d8628` | `657cc2cd14481b055bfea4fa6397eafd` | 17963 |
| level+195000 | 251460000000 | 29442948204 | `a17f79bee8058daf5b3c70bd121df3ce` | `2ec3d953d47a444d1687d94f694712c5` | 25962 |
| level+210000 | 266460000000 | 31278615290 | `db416452042c5d295f76300edaa5e474` | `19d97c5698555727d836e38d9b7c4f22` | 22936 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| level | wait_address | 56460000000 | 5128063273 | 31090 |
