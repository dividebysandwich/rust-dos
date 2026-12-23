# Outlaw Racers (1998)

## Release and setup

The Sold Out Software CD of 1999, installed with the disc's own
`D:\DATA\SOLDSET.EXE` on the built-in Windows 98 SE, with its defaults
(`C:\Outlaw Racers`). The game's version is unknown. `files.json` has
the XXH3-128 of `OR.EXE`, `ORCONFIG.EXE`, the install's `REGISTRY.REG`
and the disc, and checks that the install has no `config.dat`: each plan
writes that file itself, through `ORCONFIG.EXE`.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Outlaw Racers` and `REGISTRY.REG`. It is C: in the machine, with an
  overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

All three scenes use `voodoo3.conf`: the built-in Windows 98 SE, a
Voodoo3 drawn in software (checked at every stop), `pentium_ii`, 128 MB,
150000 cycles, from 1999-06-01 12:00:00. Each starts the same way: the
plan types `ORCONFIG` at 8 s, picks Hardware Acceleration as the D3D
device driver at 16 and 17 s and clicks OK at 18 s. OK writes
`config.dat` and starts `OR.EXE`. The named answer `program` stays
`ORCONFIG.EXE` from then on.

## Scene: intro-film

    python fixtures/run.py fixtures/outlaw-racers/intro-film.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the start above, then the game with no input. Stops
  every 2.5 s from 37 to 57 s, in the films.
- **What it reaches:** the intro films, Cinepak AVIs that the game
  decodes through `AVIStreamRead` and `ICDecompress` (#2200): the police
  radio text and the satellite link at 640x480.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 8000 | 8000000010 | 9891 | none | `ea315adfb00902e96d31a1a26b92c74b` | 0 |
| 16000 | 16000000010 | 42495 | `2e0cf2d8c34b3a917e0bc99a03cef45d` | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 17000 | 17000000010 | 45413 | none | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 18000 | 18000000010 | 48186 | `8efc09c9e4cd9afc61d83e8087aa5146` | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 37000 | 37000000003 | 2778116781 | `bcbed4bf220b0dbcb23fe02fb3dd304e` | `38e25d5f5d4030c397aab4b14e495eb1` | 7338 |
| 39500 | 39500000003 | 3144464772 | `5ee8179f3d48bb42390ca0d351604579` | `69426e332cb3a98380a1850567737d09` | 7466 |
| 42000 | 42000000003 | 3510579173 | `80e72400e8992f22c2b130eea0096830` | `48c042a1bfb471d214ffec26779ee9c6` | 7939 |
| 44500 | 44500000003 | 3876927192 | `9ef19064e6ceb8b064b5354dab3c69b4` | `f18626adecc17358ee3cc1bc1f0e0225` | 9116 |
| 47000 | 47000000003 | 4243041635 | `598dea37f4f6e4a631e9919735e76202` | `15194d3f1e670ec49ed384c6979482d0` | 9306 |
| 49500 | 49500000003 | 4609389622 | `231781b02a62e8a8ca4b4606cb38cafa` | `5607df912df5cbf76486dd314824545b` | 8445 |
| 52000 | 52000000003 | 4975504049 | `ca8b45ffb3d3f24559450358cc120f1e` | `ada6439d191636ce24ebbeca05a6d4ff` | 9100 |
| 54500 | 54500000003 | 5341852076 | `42cbc5483dca8f7dc1ebcc69dab8950b` | `c729a910a5f44d9b4eea00c0f733660d` | 16162 |
| 57000 | 57000000003 | 5707966504 | `f03018e50df6d1588db83ba097681a64` | `b6f2cc21d2d0221bc6698ba6c73215f6` | 14589 |

## Scene: menu-race

    python fixtures/run.py fixtures/outlaw-racers/menu-race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the start above, Escape at 52, 56 and 60 s through
  the films, Start on the main menu at 68 s, and Up held for 5 s from
  102 s. The last stop is at 112 s.
- **What it reaches:** a Capture the Flags race in the sun from 87 s,
  through Direct3D execute buffers on the Voodoo3; the car moves while
  Up is held. `video.voodoo.triangles` counts 278,927 triangles by 87 s
  and 1,097,395 by 112 s.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 8000 | 8000000010 | 9891 | none | `ea315adfb00902e96d31a1a26b92c74b` | 0 |
| 16000 | 16000000010 | 42495 | `2e0cf2d8c34b3a917e0bc99a03cef45d` | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 17000 | 17000000010 | 45413 | none | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 18000 | 18000000010 | 48186 | `8efc09c9e4cd9afc61d83e8087aa5146` | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 32000 | 32000000003 | 2045654340 | `c49d97cab4679b0fdd5c3e10ccd07e4c` | `094fbff7cec35dfbdf1b6b31bf21912c` | 6423 |
| 42000 | 42000000003 | 3510579173 | `80e72400e8992f22c2b130eea0096830` | `48c042a1bfb471d214ffec26779ee9c6` | 7939 |
| 50000 | 50000000003 | 4682519034 | `97cb8512e745bbdc4968d7fe54dc8520` | `e7a766e39f61b92cf25b911803ef22d3` | 9306 |
| 52000 | 52000000003 | 4975504049 | none | `ada6439d191636ce24ebbeca05a6d4ff` | 9100 |
| 56000 | 56000000010 | 5434193631 | none | `767ebb58a5bdff89e5bb38a13f19faf0` | 14312 |
| 60000 | 60000000010 | 5626428717 | none | `8368191a459979246b97c55401aed841` | 1932 |
| 64000 | 64000000383 | 5815320671 | `4bb7efbdf52d75c53638b2832fdc67fd` | `602bdd02b9454a24773b1652a90e36e5` | 643 |
| 68000 | 68000000043 | 6002220283 | none | `409d5829b3c5f1dd62ef92f1b812caf8` | 0 |
| 72000 | 72000000003 | 6566406133 | `3b04f53e10d222e96d3cc76a3ea85cc3` | `2d815a4a5a276fa0626880983a3b4769` | 13914 |
| 87000 | 87000000003 | 7586304275 | `5231023ec39c4dbe897a526de8c8ca2b` | `32cafcc26792e9306ed3362a8c4a17d2` | 25448 |
| 100000 | 100000000010 | 7935602561 | `ca56818b0941daac2d6288c42ad88375` | `9cf12e06eadee7c5cda4e706ecf0401d` | 15601 |
| 102000 | 102000000183 | 7993584221 | none | `4e7ad7c1fe0fd0ea4c099bde654d70c9` | 10283 |
| 108000 | 108000000010 | 8172436679 | `8779348aed982dee8a2ca7db6485f312` | `7db589cec714ac77a78ac1ef48900199` | 29774 |
| 112000 | 112000000010 | 8286739827 | `9b14ad98d0e00a1e5957503ac4c4ff3a` | `684e7a7393dd318be9e2f2e6980f707b` | 14267 |

## Scene: rain-race

    python fixtures/run.py fixtures/outlaw-racers/rain-race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the start above, Escape at 52, 56 and 60 s, then
  Options at 66 s, Rain in its conditions at 70 s, back to the main menu
  at 72 s and Start at 76 s. Up is held for 5 s from 110 s, and the last
  stop is at 120 s.
- **What it reaches:** the race in the rain from 108 s, with grey
  streaks over the road, through Direct3D execute buffers on the
  Voodoo3: `video.voodoo.triangles` counts 540,954 triangles by 108 s
  and 936,354 by 120 s. Rain races were drawn white before #2203.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 8000 | 8000000010 | 9891 | none | `ea315adfb00902e96d31a1a26b92c74b` | 0 |
| 16000 | 16000000010 | 42495 | `2e0cf2d8c34b3a917e0bc99a03cef45d` | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 17000 | 17000000010 | 45413 | none | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 18000 | 18000000010 | 48186 | `8efc09c9e4cd9afc61d83e8087aa5146` | `2dead9d3739be60de65d5bc9cc0e6680` | 0 |
| 52000 | 52000000003 | 4975504049 | none | `ada6439d191636ce24ebbeca05a6d4ff` | 9306 |
| 56000 | 56000000010 | 5434193631 | none | `767ebb58a5bdff89e5bb38a13f19faf0` | 14312 |
| 60000 | 60000000010 | 5626428717 | none | `8368191a459979246b97c55401aed841` | 1932 |
| 64000 | 64000000383 | 5815320671 | `4bb7efbdf52d75c53638b2832fdc67fd` | `602bdd02b9454a24773b1652a90e36e5` | 643 |
| 66000 | 66000000376 | 5908770254 | none | `72d4206ea688f1bf8d8fe8e62e4cc861` | 0 |
| 70000 | 70000000390 | 6083459339 | none | `84379be55c3b4f777d6e690ba150f552` | 14571 |
| 71000 | 71000000010 | 6085837531 | `a1f3faa1e1060c19092a5901d98fecc6` | `f1b7ab8b85926b439a777c799d79c109` | 13321 |
| 72000 | 72000000010 | 6088232579 | none | `3130a086f4e5feb535ad166bc04a22de` | 0 |
| 75000 | 75000000010 | 6312362220 | `17c4b9e9c5b66bd9ada0133ee339f657` | `85ffe39012687706ee2547666ed27514` | 13940 |
| 76000 | 76000000010 | 6360546739 | none | `ffc355bb628b71a217e8190bba6d676c` | 0 |
| 108000 | 108000000010 | 8327144949 | `9422a4dc09c40452b718a5aa74862496` | `b9bbce9585400e717f21bd5bfd653f02` | 27610 |
| 110000 | 110000000010 | 8384498101 | none | `8eeb15aa25c6a63aeb67c4992951b909` | 19160 |
| 116000 | 116000000010 | 8560691199 | `1c81e1ef27da095e5f53273a7e3c7225` | `2731ec5fbab505ee6b767f99090408a6` | 30299 |
| 120000 | 120000000036 | 8677456262 | `5dcf32fe9f202df9a1df21d6af7129a2` | `a5a345cc19775e24b99710c9c48a481e` | 32768 |

## Scene: setup

    python fixtures/run.py fixtures/outlaw-racers/setup.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the disc's installer, `D:\DATA\SOLDSET.EXE`, from
  `[autoexec]` (`setup.conf`), on the built-in Windows 98 SE with an
  empty C: (overlay) and `windows_call_log=all`. `--arg empty=DIR` is an
  empty folder; `setup.files.json` checks that it has no `WINDOWS`.
  Next is clicked on each wizard page and Finish on the last.
- **What it reaches:** the four pages of its PropertySheet wizard,
  Welcome at 20 s, Installation Directory at 26 s, Select Shortcut
  Folder at 32 s and Ready to Install at 38 s, then the copy at 60 s
  and the prompt at 95 s. Welcome and Ready to Install have no control
  with WS_TABSTOP, which is what #3874 is about.
- **Limits:** the input is at fixed times, with no waits. run.py refuses
  a CUE sheet with a subchannel file beside it, so `--arg disc` names a
  copy of the .cue in a folder that holds only it and the .img.

## Scene: setup95

    python fixtures/run.py fixtures/outlaw-racers/setup95.plan.json \
        --setup setup95 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the disc's Visual Basic 5 front end, `D:\SETUP95.EXE`,
  from `[autoexec]` (`setup95.conf`), on the built-in Windows 98 SE with
  an empty C: (overlay) and `windows_call_log=all`. `--arg empty=DIR` and
  `--arg disc=FILE` are as in the scene above. The plan clicks through
  its Acrobat, manual and DirectX questions from 6 to 15 s and on
  Install Now at 17 s.
- **What it reaches:** the setup program it starts, up to its Welcome
  dialog at 30 and 40 s. It calls OLEAUT32's VariantChangeType 6 times,
  with the string functions and the font and picture objects.
- **Limits:** the input is at fixed times, with no waits.

### Results

Builds: main at 71cf60b05, and #3995 at 3d0c1d6b9 and a0ed2682b, one
run each, from power-on. All three gave this table.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 6000 | 6000000010 | 693646 | `79878428d32f635da346271a7ce20c98` | `ff093b7b9119016c3e498d4e274afb4c` |
| 9000 | 9000000010 | 824012 | `d2650e1d3d9ac7cbe4f4b8ed93cf64b7` | `ff093b7b9119016c3e498d4e274afb4c` |
| 12000 | 12000000010 | 980128 | `8b9f6ce8ffbaaf25148a7fad33df591c` | `ff093b7b9119016c3e498d4e274afb4c` |
| 15000 | 15000000010 | 1145398 | `f8984aec8bb7c40333ea296026775cd9` | `ff093b7b9119016c3e498d4e274afb4c` |
| 17000 | 17000000010 | 1296833 | `60897832fa643a3009749c58a4158d04` | `ff093b7b9119016c3e498d4e274afb4c` |
| 30000 | 30000000010 | 57007924 | `aeca30fc41af3f81c2b81cec9ba88695` | `ff093b7b9119016c3e498d4e274afb4c` |
| 40000 | 40000000010 | 57031018 | `aeca30fc41af3f81c2b81cec9ba88695` | `ff093b7b9119016c3e498d4e274afb4c` |

### On the ToadForce

The `toadforce` setup of `rain-race.plan.json` runs the scene on the
ToadForce, drawn in software: `toadforce.conf` is `voodoo3.conf` with the
ToadForce for the Voodoo3 and a 16-bit desktop (`windows_color_depth=16`),
the Voodoo3's. Its named answers add `/api/win32/ddraw`'s `copies`. It
reaches the palettized textures that #940 samples in place: at the last stop
the branch of #940 had written 28 palettes and made no copy, where its first
commit (the counters alone) had made 28 copies of 1,729,024 bytes. Their
pictures, instruction counts and audio are the same at every stop.
