# Alien Legacy 1.10 (CD)

## Release and setup

The scene installs the game from its disc, and nothing has to be
installed beforehand. The disc is the CD release, version 1.10 (the
README on the disc is dated March 22, 1995). Its image's XXH3-128 is in
`files.json`.

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `SIERRA`, so look at the
  folder before a run. The run copies it and writes to the copy.
- `--arg disc=FILE` is the game's disc image (a CUE sheet with one data
  track), which is D:.

The plan makes the game's settings itself: it runs the disc's
`INSTALL.BAT` and the `SETSOUND` that the install starts, and picks the
sound drivers there.

## Scene: install-solar

    python fixtures/run.py fixtures/alien-legacy/install-solar.plan.json \
        --setup sb16-gus --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `INSTALL.BAT` on D: from the configuration's
  `[autoexec]`. The plan presses Enter through the installer, accepts
  `C:\SIERRA\ALIEN` and picks the optimal install (`O`) at 15 s. The
  installer starts `SETSOUND.EXE` (Miles Design's AIL 3.02 setup), in
  which the plan picks "Gravis UltraSound MIDI Synth" for the music and
  "Creative Labs Sound Blaster 16 or AWE32" for the digital sound, each
  detected automatically, and leaves with Done at 60 s. At 64 s it types
  `AL` at the prompt, which starts the game under DOS/4GW 1.97. The
  intro plays to its end, and the main menu shows at 200 s. The plan
  clicks Start New Game, the Power button of the science officer's
  welcome at 214 s, and the bridge's window at 220 s, which opens the
  3D view of the solar system. The stops are from 6 to 246 s.
- **Setup:** `sb16-gus.conf`, with the emulator's default machine: a
  486, 16 MB, the SVGA card, an SB16 at 220h (IRQ 7, DMA 1 and 5) with
  an OPL3, a Gravis Ultrasound at 240h, and the MPU-401 at 330h. The
  empty folder is C: (copied), the disc D:. 60000 cycles, from
  1995-06-01 12:00:00. `audio_peak` is on.
- **What it reaches:** the installer's text screens and SETSOUND's
  detection of the GUS and the SB16; DOS/4GW with the game's 16-bit and
  32-bit protected-mode code; the intro film in mode 13h, which waits
  for the retrace through port 3DAh (`activity.status_reads`); the
  game's software 3D in the solar system view; the music on the GUS and
  the speech on the SB16. Much of the game's protected-mode code calls
  DOS (INT 21h) and the mouse driver (INT 33h) through DOS/4GW, and the
  recompiler leaves the INT and IRETD of that path to the interpreter
  (#1275): `dynrec.calls.fallback_top` in `/api/stats`, which is saved
  with each stop's answers, counts them. The plan doesn't name it, so
  `compare.py` doesn't compare it: read it from both runs' answers.
- **Limits:** the game's own settings are its defaults (game speed 4).
  The scene doesn't reach a colony, a vehicle, the planet maps, a saved
  game or the game's own videos in its library. Which science officer
  greets the captain differed between a run of this plan and a session
  played by hand at `cycles=auto`, so a change to what the game takes
  its choice from (the clock or the timer, going by that) can change
  that picture and the ones after it.

### Results

Build: main at f4c8e5f1, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout, and none reused. Two runs gave the
same results, with the runner at 96d2f7d3. The pictures show the
installer to 20 s, SETSOUND from 33 to 60 s, the prompt at 64 s (taken
before `AL` is typed, under the DOS/4GW banner that SETSOUND left), the
intro from 70 to 180 s, the main menu at 200 s, the welcome at 206 s,
the bridge at 220 s and the solar system from 226 s. The audio peaks
are at or near full scale from 80 s on (#2625).

At 246 s, `/api/stats` (saved with every stop's answers) has 22,670
idle proofs and 1,017,376,216 instructions skipped. Of the recompiler's
83,548,144 fallbacks by then, 43,867,303 are IRETD and 17,653,032 are
INT, and from 64 to 200 s (the game's start to its menu) 35,949,459
IRETD and 14,502,497 INT.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 6000 | 6000000016 | 3419420 | `210615ad14f36108963cabd5b9fc1928` | `093536a4c0f79ed1b851d14c6eb5e89f` | 0 |
| 9000 | 9000000016 | 3491909 | `1b5e3e8751d1bb86f7c314164e5cd223` | `96f44c54c658a3a0b3c62f32595a90a6` | 0 |
| 12000 | 12000000016 | 3563304 | `92ad6ccc241977afe5e1fadc22172281` | `6593ab38d0b1a7322550c73c293c0fc0` | 0 |
| 15000 | 15000000016 | 3789118 | `132b7492694cfd1bd39333ee7006b448` | `c2d11a0c7b7e0e50630420e4dc6bbbf9` | 0 |
| 20000 | 20000000016 | 8747789 | `09ef55e00fc55fcdcc92efbc6afba2fc` | `041a8ffb1fc3f5b603467c53c9b673c4` | 0 |
| 23000 | 23000000016 | 8837997 | none | `a2a39f7cd61418dcca03f543b601de39` | 0 |
| 26000 | 26000000016 | 8912295 | none | `7e73a5c2bfb5d49db45e723f72647ddb` | 0 |
| 29000 | 29000000016 | 8926948 | none | `2408488b84acc147d3d148a113f39f3a` | 0 |
| 33000 | 33000000000 | 220487925 | `27f1bb3599724bbb255c6d9eea56f1eb` | `3ec8fbb6e58795a5cd1187c306cf0b92` | 0 |
| 36000 | 36000000000 | 367997347 | `1f0360e5dd24573eb0d9abee1e0deea9` | `c80060f9b3a39499ca9e7b27aa8df8d3` | 0 |
| 40000 | 40000000000 | 567320458 | `41f30609d7e043b12af6d037b5438710` | `51ba2b3137d304fac982dd22e5bc1e16` | 0 |
| 43000 | 43000000000 | 714575810 | `09c63f782f5de6b96aacfe5da971cd65` | `afb880eca974a607e7e8ade2b97c60a6` | 0 |
| 46000 | 46000000000 | 862389569 | `b78aaa7a9da9e01eedcd0771c3edc18b` | `80001c3dd5e757ac2062be82729d2a20` | 0 |
| 50000 | 50000000000 | 1086902664 | `02f54f8966d3591d93a8a0ffa09c3e22` | `d1789c834d0045db2f1c12162e7001ba` | 0 |
| 53000 | 53000000000 | 1238311930 | `3daad25b01c618d9cf429f7f66160a1b` | `b48c0269838db5b938e1acd3b0210ba7` | 0 |
| 57000 | 57000000000 | 1445039148 | `36277fef117b81003ccdf7f6dda9c48c` | `ac21d5cbd4c345fad34af827c8a37516` | 0 |
| 60000 | 60000000000 | 1590267074 | `a7112b46bff4c0610e67ebabdeaf9636` | `40d45c7f5c2a76a1ee8d21a691fa3a30` | 0 |
| 64000 | 64000000016 | 1621259947 | `57198342fbf234f521934524bf328f3a` | `c4d9ae8a56d57a763512d371466277ce` | 0 |
| 70000 | 70000000000 | 1914857050 | `aecbda2d330b2f8884f88990437da10e` | `530efcaabece2575e04fe799c8bdedff` | 0 |
| 80000 | 80000000000 | 2337458905 | `3760549b37434b8d57356a010f38ffb4` | `11cd8d77c3fd8c7ca76a602ccaca3a69` | 32768 |
| 100000 | 100000000816 | 3297451851 | `cb14afda8ac6ebafaf2d7152b3558ff0` | `a51d06fb494f73b9e99af05c2bdb1814` | 32768 |
| 120000 | 120000000000 | 4267337935 | `eed59939e6570e5d464d4b4ed438bee7` | `3bf011f75181b0b47fb6b5fec4f026ab` | 32768 |
| 140000 | 140000000500 | 5223808748 | `a1952ee1da4a6b48c3d5bcf353782b58` | `ae9702a77a273baf0a014d56c1e051a7` | 32768 |
| 160000 | 160000000000 | 6167373014 | `30b320e355648779f19a816767729ed8` | `a28aee4c8cb1c6b92fd25d14befb3f67` | 32768 |
| 180000 | 180000000166 | 7116787927 | `eee94b81914238684d31bb13bdb0028c` | `50621a08e2d174f31cdb7f5a3a48a8b5` | 32768 |
| 200000 | 200000000000 | 8164137343 | `1df8029a5f10474e6b6b797716b441ba` | `6c452d682c83fc8efb2dd7910c2fb155` | 32767 |
| 206000 | 206000000000 | 8452200929 | `ec293d292b1759196de35df5779ba185` | `07e7899a4bdba7df8457ad03ce94e401` | 31047 |
| 214000 | 214000000000 | 8881856260 | none | `731cbaf43e5876080685348bad582dfe` | 32713 |
| 220000 | 220000000000 | 9219303689 | `9ba0f1878bfec9b9ace4de330964930e` | `6256dbfe58ca961467d013cce69b9a5f` | 32767 |
| 226000 | 226000000000 | 9517165236 | `559e9e5291a15e9040cdf1a2e4d854ec` | `25f0cd82293c6e1d9d6dc5c4b77ba08a` | 32767 |
| 236000 | 236000000000 | 10079833636 | `1eddd2a9bd032c6520f593a2318b73a9` | `c23d5dd9907bb560fb02ada02fb6f897` | 32767 |
| 246000 | 246000000000 | 10641659411 | `aff6868240519566b7566275fd322d08` | `367774b269338fcf7122b03be06d98a6` | 32767 |
