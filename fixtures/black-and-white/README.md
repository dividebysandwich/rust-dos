# Black & White (2001)

## Release and setup

The USA rerelease CD, as a Redump bin/cue, installed with its own setup
on the built-in Windows 98 SE. Its version is unknown. `files.json` has
the XXH3-128 of `runblack.exe`, the install's `REGISTRY.REG` and the
disc.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Program Files\Lionhead Studios Ltd\Black & White` and `REGISTRY.REG`.
  It is C: in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

From 56a379298 (#3163) until #3323 was fixed, main failed the game's
reads of the first track's pregap, and the game took a page fault
before 60 s and exited to the desktop. Its results below are from the
last main before that, and the fix's branch repeats them at every stop.

## Scene: prologue

    python fixtures/run.py fixtures/black-and-white/prologue.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `RUNBLACK.EXE` from power-on. Escape every 10 s
  from 20 to 70 s through the intro films, the made-up name `abc` at
  90 s and Enter at 95 s. Stops every 5 s from 150 to 300 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_ii`, 256 MB.
  150000 cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the in-engine prologue from 150 s: three figures on
  the path through the palms, then the night sky by 300 s.
  `RUNBLACK.EXE` still runs at the last stop.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at b469c77ba, the last main before #3163. One run, from
power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000010 | 2580482311 | none | `2b9b70696deb4676418277d2a4b7c32f` | 0 |
| 30000 | 30000000003 | 2911688632 | none | `2e0357ae49238bf2ae20c60725bf1056` | 3332 |
| 40000 | 40000000003 | 4314288755 | none | `ad2827218fbfd64bd53dcf34d9a2fc91` | 15814 |
| 50000 | 50000000003 | 5730275879 | none | `ce744e1d744d6b5473c0132172a66cab` | 26095 |
| 60000 | 60000000003 | 7135347059 | none | `1bff62fc6edb04dbeb1c44b10af9f4f2` | 25890 |
| 70000 | 70000000003 | 8525320874 | none | `7327f93dbd8961df11070d4626ce998b` | 24868 |
| 90000 | 90000000003 | 11497213876 | none | `aa72008f506664c9f13e68c837d54fca` | 0 |
| 95000 | 95000000003 | 12241429706 | none | `2e17f41d88454c159c1dbd1f3383acf5` | 0 |
| 150000 | 150000000003 | 20466269734 | `7088a91548c5ffc7bb4819da5e34df50` | `9f181c9737852a7646d92bf405cbe2ee` | 19104 |
| 155000 | 155000000003 | 21211898931 | `a990fc13b485ba0c8f8feb916bf226ce` | `0ecbc96d255b52c0c05d5e374b16da33` | 6165 |
| 160000 | 160000000003 | 21954766358 | `7a2f8e56b80735c2c7445bd7df223857` | `6ebea15eb824e16bc5b347decb3bd3b9` | 5526 |
| 165000 | 165000000003 | 22699370448 | `6121e10ad0512bf2244053379308c073` | `2c15d5a5121310a9515b4758821ae6d4` | 20793 |
| 170000 | 170000000003 | 23443510266 | `0b4dde81827eec0e80ce2d30939731fa` | `8377f124581b8ab48db30ba93b4b992c` | 19764 |
| 175000 | 175000481790 | 24186414881 | `70117f82d1dd8a3d3b4332f472fb1416` | `16cdd74c3f23ca35f7728b6c9c4b79c4` | 13830 |
| 180000 | 180000000003 | 24922106122 | `12bb1be72957f48e5184dd98b35a8b8d` | `5b82099d65bd66589ae7d6c4b6313f77` | 32768 |
| 185000 | 185000000003 | 25544914885 | `c4b366bc2bd90b5bba667e2bbdf2f4d9` | `5480f15192ad0702935a1ebe5f802df4` | 8817 |
| 190000 | 190000000003 | 26247354220 | `bb821c85bb006ec6deb8e12b4b20d619` | `c72941bcb82bcece618f22e6887c90cc` | 22789 |
| 195000 | 195000000003 | 26980014349 | `ca52d4596cb238cd9e215bc6507a7a49` | `e3c15c62cb3668153e6bfd704c0bf797` | 32768 |
| 200000 | 200000000003 | 27686021528 | `ef470f61dbc26aa26f20cdfcabdadf57` | `a9d180b1b59126e2a558abce5cad1389` | 32768 |
| 205000 | 205000000003 | 28280656890 | `27ba2feb250ae8926a0c5cbbdf265bd5` | `5c809e060f4d2acfb50c04654df3c714` | 19944 |
| 210000 | 210000000003 | 28948797629 | `426af6fb79f4c983c4c62cf56fed73b1` | `4e3918b41ad0df7833edc06fde9a1544` | 8951 |
| 215000 | 215000000003 | 29662721531 | `be5e24358d19403f39958ba1fe6826c2` | `6711fad344a7c25487aa2195da6603e2` | 9131 |
| 220000 | 220000000003 | 30384301175 | `6555a307ccfc05ade0417aaab41d8c9f` | `7a8dac5b881575ce6041a86fab8dd727` | 29832 |
| 225000 | 225000000003 | 31104444898 | `0b9a57e62056fc0134f71f0fd21385dc` | `6df7c0e2113358bb816ae3a7b4db3dc5` | 30076 |
| 230000 | 230000216203 | 31826575776 | `2c901890385b1048856c01f35018f2d4` | `c0ec187fce1e422678dd015c12007031` | 30175 |
| 235000 | 235000000003 | 32548288022 | `f7cd8bed75253eab3b6b07cc0aab86e8` | `65beaa5e2b13572a98da3fb93cc55648` | 31389 |
| 240000 | 240000000003 | 33270278224 | `8efb19090894448620828458a3545a92` | `8cd80efbddfe21d527542d60f2c0fedb` | 31726 |
| 245000 | 245000000003 | 33990806167 | `b746742cddab912d8bb403dfa3169a2d` | `58cc50a931e82a10525f3ad1b7e641e1` | 31664 |
| 250000 | 250000000003 | 34711049027 | `413b3a52f64e0c3426717a32b0ff5b92` | `ac558126edff7e6ed9ed2ddd5c71f609` | 32005 |
| 255000 | 255000000003 | 35432452328 | `e9220f4362e90d4b70adb77eff7666fa` | `4fda2c9b1f5d6d600a57236f03b5df44` | 30598 |
| 260000 | 260000000003 | 36137261894 | `1250272688fdf1c179f40fa2759b9c03` | `de8899aad90708e137d62db27eb77711` | 32764 |
| 265000 | 265000000003 | 36860515992 | `3309ac806e583c6893eca1937c7e44dc` | `9c6e6cece12f7b37385e7df765c2d593` | 30398 |
| 270000 | 270000000003 | 37579131386 | `04dbdf11bb788a44773c567d9e7c3a95` | `3fdcec79e83a6f589d092c9df06b3573` | 31587 |
| 275000 | 275000000003 | 38300069786 | `02937c9a753da2db060cc40b86875146` | `33b2469ba74f001b5bfacb9b451b567f` | 32310 |
| 280000 | 280000000003 | 39018825735 | `313cd8fc7a69ddac053ab438f6441b46` | `96d30af84c6664dfd18c1c3039fee763` | 31429 |
| 285000 | 285000000003 | 39724678791 | `ed42211aa6d5f34f86d0e0dd9e57180c` | `00a728ea863067ce20b412c2ca613e66` | 10545 |
| 290000 | 290000000003 | 40445912054 | `31b32fe6f5c6bdb2209af17aa58d9ec7` | `e290482bdcae9a10d0b4aba1e6f3573e` | 9862 |
| 295000 | 295000000003 | 41167396763 | `c9c971f2fd737e06fa4987da07889afa` | `45d4a3dc1c1882455ba6168e2032eda6` | 14560 |
| 300000 | 300000000003 | 41889431567 | `fccf267755e8e0ad26bd40f42528cce8` | `029782e5edc52fdc1bbde4c76908eac8` | 11628 |
