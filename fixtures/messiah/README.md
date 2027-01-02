# Messiah

## Release and setup

GOG's release, which has Shiny's Update 0.2, without GOG's own files.
`files.json` has the XXH3-128 of the program, its settings and the sound
files that the scene plays.

- `--arg game=DIR` is C: in the machine: the game's folder as `Messiah`.
- `--arg cd2=FILE` is D:, a CUE sheet of the game's second disc, which
  holds only music. GOG has its tracks as `Music\TrackNN.ogg`. The sheet
  names those files as they are, 01 to 33 (the disc has no track 34, so
  `Track34.ogg` is left out). GOG has no `Track04.ogg`, and the sheet
  gives that number to the last second of `Track03.ogg`, which is silent:

  ```
  FILE "Track03.ogg" OGG
    TRACK 03 AUDIO
      INDEX 01 00:00:00
    TRACK 04 AUDIO
      INDEX 01 05:06:32
  FILE "Track05.ogg" OGG
    TRACK 05 AUDIO
      INDEX 01 00:00:00
  ```

## Scene: first-level

    python fixtures/run.py fixtures/messiah/first-level.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg cd2=FILE

- **What it runs:** `MESSIAHD3D.EXE` from its start: the opening films,
  skipped, the menu, a new game, the first level's scripted fight and then
  the player's steps and shots, until the level's music has ended once.
- **Setups:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software, `pentium_iii`, 128 MB, with the game fixes
  `messiah-music-loop` and `messiah-stereo`. `toadforce-shipped.conf` is
  the same with `game_fixes=none`. 200000 cycles, from 2000-06-01
  12:00:00.
- **What it reaches:** the CD's track 4 in the intro and track 1 in the
  level (`mciSendCommand` with MCI_PLAY and MCI_NOTIFY), the menu's music,
  films, voices and effects through DirectSound, and Direct3D.
- **What to look for:** at the last stop the CD audio in the answer to
  `/api/status`. With `messiah-music-loop`, track 1 plays from its start
  again. Without it the CD has stopped.
- **Limits:** the level is waited for by the address of its first
  MCI_PLAY. The keys in the menus are at fixed times after the first film
  begins.

### Results

Builds: 9255c7102 (#5725) for `toadforce`, and b1b56a5e4 (#5716) for
`toadforce-shipped`, which turns every fix off. From power-on. b1b56a5e4,
whose one fix did what the two do, gave the same results as 9255c7102.
Both setups draw the same pictures.

`toadforce`: at the last stop the CD plays track 1, at 00:10:40.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 500 | 500000000 | 89395831 | none | `fd93e06b99179651102ed81b6a33be2d` | 0 |
| film1+21000 | 36900000005 | 3553242948 | `fd6025ac177bf2c0aabaab2e1072b3eb` | `48d25907a676f2bbb43449a5a52cdbc1` | 22937 |
| film1+31000 | 46900000000 | 4424435884 | `67e1b58ed823e1a7dc8eb1727486463d` | `b2609f93a83dca6cd103f15e6103d93f` | 20781 |
| level+20000 | 70030000000 | 8857683945 | `84b57df5cce6b2b26aa7c69733a430cb` | `d29da5ea55541973c5a978f7769b93b6` | 27756 |
| level+64500 | 114530000000 | 17419225143 | `328b5723c91352b18bbe91140c3bdc95` | `a98815819790d8b79cb92b93ccf164da` | 26665 |
| level+195000 | 245030000000 | 42816772154 | `b525dbcb08bad4c5eeb0f137de5eb642` | `99ce382bdd50dc13bb822e80f1e96d87` | 28175 |
| level+210000 | 260030000000 | 45735211767 | `99d542ae4547bc4ec8dc698f4fd3a4db` | `1b857119a312445769b3032ae86c9bcb` | 25298 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film1 | wait_address | 15900000000 | 3139484292 | 15390 |
| level | wait_address | 50030000000 | 5019812779 | 2130 |

`toadforce-shipped`: at the last stop the CD has stopped at 02:54:36.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 500 | 500000000 | 89395827 | none | `0cf1340301e925bebf040d3ac00dda51` | 0 |
| film1+21000 | 36900000005 | 3553242803 | `fd6025ac177bf2c0aabaab2e1072b3eb` | `63597a36170ebbe83039d8a65a74b0b4` | 16453 |
| film1+31000 | 46900000000 | 4424435739 | `67e1b58ed823e1a7dc8eb1727486463d` | `23a7894247415a6a5794e4ea5a73c40d` | 18123 |
| level+20000 | 70030000000 | 8857683514 | `84b57df5cce6b2b26aa7c69733a430cb` | `c465a978fd7edc5925e9e6c3eee50d3e` | 27577 |
| level+64500 | 114530000000 | 17419225829 | `328b5723c91352b18bbe91140c3bdc95` | `17933fd09e1b310ceeb24211feb0a857` | 26504 |
| level+195000 | 245030000000 | 42816772840 | `b525dbcb08bad4c5eeb0f137de5eb642` | `e9f87af9f96862791d7900e95aa1dd2c` | 25906 |
| level+210000 | 260030000000 | 45735212453 | `99d542ae4547bc4ec8dc698f4fd3a4db` | `65be6e356b03771f295eac96d659ff16` | 22924 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film1 | wait_address | 15900000000 | 3139484288 | 15390 |
| level | wait_address | 50030000000 | 5019812348 | 2130 |

## Scene: first-level-glide

    python fixtures/run.py fixtures/messiah/first-level-glide.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg cd2=FILE

- **What it runs:** first-level's input in the Glide version,
  `MESSIAHGLIDE3X.EXE` of 17 March 2000, which GOG's release has beside
  Update 0.2's Direct3D program. `first-level-glide.files.json` has its
  files.
- **Setups:** `voodoo3.conf`, as `toadforce.conf` but with a Voodoo3 drawn
  in software, and with the game fix `messiah-stereo`.
  `voodoo3-shipped.conf` is the same with `game_fixes=none`.
- **What it reaches:** as first-level, with Glide 3 in place of Direct3D.
- **What to look for:** at the last stop track 1 plays from its start
  again in both setups: this program creates its window before it opens
  the CD, and needs no fix for its music. The fix's stereo shows only in
  a recording. Set `cdaudio=0` under `[mixer]` in a copy of the setup,
  which leaves only DirectSound's sound, and record `/ws/audio` during
  the run: without the fix the left and the right channel are the same in
  every sample.
- **Limits:** as first-level's.

### Results

Build ce42e7794 (#5819), from power-on. Both setups draw the same pictures.

`voodoo3`: at the last stop the CD plays track 1, at 00:10:43.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 500 | 500000000 | 89469903 | none | `5364204f5bb6460ca0ce5ad3b898d794` | 0 |
| film1+21000 | 36900357955 | 3231411930 | `5062271692c5443a1cfcab00175f457f` | `b94360b14e046c1aa4d2860b6c3e8014` | 22937 |
| film1+31000 | 46890000000 | 3969337120 | `d1a7240d94fe8af4c314076d670a22c0` | `ce4ef5944fd90e925403509b64f86945` | 22065 |
| level+20000 | 70160000000 | 7698123727 | `dbd554e3d9be889ad674d9e9ad16269c` | `a193352d3cd8bcd8ddf57b2015b0a3e4` | 27830 |
| level+64500 | 114660000000 | 13791245592 | `c7a7ea30ce94b0d5f6df1a8ad1c99808` | `d9fee742ae0f02e85d069601e92892cc` | 27627 |
| level+195000 | 245160000000 | 32735009872 | `5bd76844ccbbff28d97c72f33d513232` | `65d48a0b39bb6579700dec2583f1dfaa` | 28960 |
| level+210000 | 260160000000 | 35023849553 | `2fa7541640d9f9ecdb5645758cdb1484` | `fc9fd301c21ee2421e7e0d659b7bdb27` | 25542 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film1 | wait_address | 15890000000 | 2881189892 | 15380 |
| level | wait_address | 50160000000 | 4556770535 | 2210 |

`voodoo3-shipped`: at the last stop the CD plays track 1, at 00:10:43.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 500 | 500000000 | 89469902 | none | `98b41dde1ed9a46ce80d9b1bcf7624b7` | 0 |
| film1+21000 | 36900357955 | 3231411929 | `5062271692c5443a1cfcab00175f457f` | `2e0727bd9ddd099c26ba87a0896a06c7` | 16491 |
| film1+31000 | 46890000000 | 3969337119 | `d1a7240d94fe8af4c314076d670a22c0` | `eb1c738d3d843d74a79fcf89ed6b7632` | 21973 |
| level+20000 | 70160000000 | 7698123726 | `dbd554e3d9be889ad674d9e9ad16269c` | `3137d11791cdb101308a6fa2c920e0e4` | 27830 |
| level+64500 | 114660000000 | 13791245591 | `c7a7ea30ce94b0d5f6df1a8ad1c99808` | `5c19e2f71c0d2ca03a7d4cdb5d5d196b` | 27627 |
| level+195000 | 245160000000 | 32735009871 | `5bd76844ccbbff28d97c72f33d513232` | `f3f36a0851d55534d9267c51859e7a40` | 26408 |
| level+210000 | 260160000000 | 35023849552 | `2fa7541640d9f9ecdb5645758cdb1484` | `bf98cdb22f306efffceba55adfdfbb3e` | 25460 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| film1 | wait_address | 15890000000 | 2881189891 | 15380 |
| level | wait_address | 50160000000 | 4556770534 | 2210 |
