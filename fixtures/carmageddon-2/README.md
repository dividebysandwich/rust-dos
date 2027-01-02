# Carmageddon II: Carpocalypse Now (1998)

## Release and setup

Carmageddon II: Carpocalypse Now (Stainless Software / SCi), the
European Sold Out Software re-release on one CD, installed with the
disc's `SETUP.EXE` (run from D:, not the autorun launcher) on the
built-in Windows 98 SE, to the default folder. QuickTime 3.0.2, which
the setup offers, is installed with its default options; DirectX 6 is
declined and the box that opens the readme is cleared. The game's exact
version is unknown (the readme says "Sold Out Software Readme V.2.5"),
and no patch is applied.

The XXH3-128 of the launcher `carma2.exe`, of the two programs it
starts, of the Smacker library, of the force feedback library, of the
game's 3dfx renderer files, of the data archives the scene reads, of
`REGISTRY.REG` and of the disc image are in `files.json`. Nothing else
in the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Carmageddon II Carpocalypse Now` and
  `REGISTRY.REG` in it. The run writes to an overlay, so the folder
  doesn't change.
- `--arg disc=FILE` is the game's CUE sheet, with its BIN files beside
  it, which is D:.

## Scene: nice-beaver

    python fixtures/run.py fixtures/carmageddon-2/nice-beaver.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `CARMA2.EXE` from power-on. A wait for the
  launcher's picture, then clicks on 3DFX (Glide) and Launch, and a wait
  for a frame of the SCi logo film that the game plays first. 2.5 s
  later, Escape held for 1.2 s skips the films; a wait for the race
  select screen follows. A click picks the first race, Nice Beaver, and
  a wait for the difficulty screen follows. Two clicks on that screen
  (the skill level and OK) start the race. 23 s after the difficulty
  screen the car is on the grid, and keypad 8 held for 4 s drives it
  off. The last stop is 29 s after the difficulty screen, in the race.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (`video.voodoo.opengl` false, checked at every stop),
  `pentium_ii`, 128 MB, the built-in Glide. 150000 cycles, from
  1998-10-19 12:00:00.
- **What it reaches:** the game's 640x480 Glide menus and the race,
  through Glide's linear frame buffer and its triangle path. By the last
  stop, the log's `[W32]` GLIDE2X lines show 931 write locks (`grLfbLock`)
  and 581 `grLfbWriteRegion` calls. `video.voodoo.triangles` counts
  424,213 at the race select screen and 1,224,267 at the last stop, and
  `activity.flips` 541 and 1,155. CD audio plays through MCI, with 36
  `mciSendCommandA` calls by the last stop: track 4 in the menus, track 9
  in the race (`audio.cd` in the named answers).
- **Limits:** the intro is skipped, so only its first seconds play. A
  run that let it play out ended in a guest access violation before the
  race select screen (#3588). The race's frames change all the time and
  give no stable picture to wait for, so keypad 8 goes in at a fixed
  time after the difficulty screen; on a build that loads the race more
  slowly the car can still stand at the grid when the hold ends. Only
  one race is played, with no pedestrians or opponents hit on purpose.

### Results

Build: main at f60ed916b. One run, from power-on; a second run of the
same build gave the same results (`compare.py --repeat`).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000003 | 149368864 | none | `31805d0bb1ef1a2a3c12cf6eed5512df` | 0 |
| launcher+500 | 1510000003 | 225867856 | `c806d1cd12929adf4adbb993340e5c78` | `31805d0bb1ef1a2a3c12cf6eed5512df` | 0 |
| logo-film+2500 | 14480000003 | 1453823836 | `534a6a8d048a67e5e51eb5f9a231aaa1` | `4d8c0d00c94154aea59986272e7a6809` | 32768 |
| race-select+500 | 29143041803 | 2746764664 | `c1698bd20e84b4c5c58d0a34fdb7fc34` | `6907e7ecc006ae72fc68e1c5162058c1` | 17932 |
| difficulty+500 | 33663972390 | 3063950279 | `64edff80fb537c5b81fec5206c5de7eb` | `d21132bc59ecef4607f6f3d7a1954f23` | 27218 |
| difficulty+23000 | 56150000003 | 5615324585 | `a8c64eef87f9418f5391bc5932e98c19` | `35328084d67d8d69dca3d11d19a4a4f5` | 32768 |
| difficulty+29000 | 62150000003 | 6377116721 | `15a2a693a7fefb10bd272691ac445578` | `19c828238c1795705d3ef1a3af495ea3` | 32768 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| launcher | wait_frame | 1010000003 | 150868864 | 0 |
| logo-film | wait_frame | 11980000003 | 1213928217 | 10000 |
| race-select | wait_frame | 28642569956 | 2704629110 | 12932 |
| difficulty | wait_frame | 33150000003 | 3029756881 | 3760 |

## Scene: sold-out-setup

    python fixtures/run.py \
        fixtures/carmageddon-2/sold-out-setup.plan.json \
        --setup sold-out-setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=EMPTY --arg disc=FILE

- **What it runs:** the disc's autorun program, `Setup.now.exe`, from an
  empty C: (EMPTY is an empty folder). Its AutoFix installs Shockwave 8,
  after which the Sold Out menu comes up. "install game" there starts the
  game's setup, which installs to the default folder without QuickTime and
  DirectX 6. The menu's "exit" goes back to the prompt, and the installed
  `CARMA2.EXE` is started there, up to the race select screen.
- **Setup:** `sold-out-setup.conf`, the built-in Windows 98 SE at 800x600,
  a Voodoo3 drawn in software, `pentium_ii`, 128 MB. 150000 cycles, from
  1998-10-19 12:00:00. `sold-out-setup.files.json` lists the disc.
- **What it reaches:** IMAGEHLP's SearchTreeForFile (two calls), and the
  Flash control's animation, which it reads through URLMON with
  CreateURLMoniker, RegisterBindStatusCallback and BindToStorage (two
  bindings). Visual Basic's request for an enhanced metafile as the menu
  closes, CreateEnhMetaFileA, fails (#4197), and the menu ends with exit
  code 0.
- **Limits:** something on the menu always moves, so the inputs from the
  menu to the game's setup come at fixed times after Shockwave's last page,
  with seconds to spare. The first click waits 3 s, because the launcher
  keeps its window disabled until its splash screen has closed. The Help
  page isn't shown. Without SearchTreeForFile the scene stops at its first
  wait, on the launcher's box "Function sysFilefind has returned error
  code."

### Results

Build: a413a1053. One run, from power-on; a second run gave the same
results (`compare.py --repeat`).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1000 | 1000000010 | 671537 | none | `b7ace4c424df7d9221d5d1ad5835e81a` |
| problems+3000 | 4040000010 | 923270 | `90ee2480a860088d836930820283e2aa` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| exit-programs+500 | 4730000010 | 961645 | `fdde2cbc912c4806ac8e210731219e96` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| language+1000 | 6850000010 | 166091625 | `72ab965fc2dfd86184ca6c83cb7db2be` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| english+1000 | 8030000010 | 166094660 | `c1ec9cb6c47e40ea7877f679af18ec43` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| shockwave+500 | 8740000010 | 169308943 | `1bc24672dc110247fd83daa640a20caf` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| shockwave-done+500 | 13940000010 | 531725838 | `fe604542d081a9ed0c105e69ee10e125` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| shockwave-done+50000 | 63440000010 | 1434461526 | `a7ff206f364eac3706e1678afced76ac` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| shockwave-done+66000 | 79440000010 | 1497974802 | `3ea134ac6e1b651c0cbcf5d19f872cdf` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| shockwave-done+76000 | 89440000010 | 1532753074 | `8d45a448c589774e3fcc93f309e54630` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| shockwave-done+86000 | 99440000010 | 1570988965 | `ecaf088c6ce84ab61ef3a0d34bca47fe` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| welcome+500 | 101750000010 | 1804996482 | `e7a7abb3c0a7c42a9d1a8f20f6820af0` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| folder+500 | 102330000010 | 1807467001 | `5f4cac9a9f1fd7c4f387e9f771b548d0` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| quicktime+500 | 111560000010 | 2467266652 | `91fffef6890f6ff9ba9c0bf10d3b1cc5` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| directx+500 | 112140000010 | 2467589703 | `b8094b66ac0a8b6c729e6ebfd91e4747` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| complete+500 | 117900000010 | 2473778227 | `ca216b999e01c00a006bbbbbd8bb9ac6` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| complete+10000 | 127400000010 | 2710057173 | `f67895e5419e3f5b1bce4eed740baa27` | `b7ace4c424df7d9221d5d1ad5835e81a` |
| prompt+500 | 128080000010 | 2715476905 | `f19a1c1d0ec3841c918e0d701c4dcbb6` | `750d5e26bb9741127c10e2b6f9af4680` |
| launcher+500 | 130290000003 | 2793054280 | `7c0ab49b78c0e662fa43f0f366146031` | `6f99c98be38b0bc5365e59f2c90f07db` |
| logo-film+2500 | 142790000003 | 3959672551 | `97e6e5aaa198fc38ee28c7a9c0f0ec7c` | `11d5c0df77a14ae9b46e7028400c4cc4` |
| race-select+500 | 156696672350 | 5187509526 | `c1698bd20e84b4c5c58d0a34fdb7fc34` | `11d5c0df77a14ae9b46e7028400c4cc4` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| problems | wait_frame | 1040000010 | 825758 | 30 |
| exit-programs | wait_frame | 4230000010 | 960492 | 10 |
| language | wait_frame | 5850000010 | 166089319 | 1040 |
| english | wait_frame | 7030000010 | 166092263 | 0 |
| shockwave | wait_frame | 8240000010 | 169307790 | 30 |
| shockwave-done | wait_frame | 13440000010 | 531724685 | 4620 |
| welcome | wait_frame | 101250000010 | 1804704979 | 1630 |
| folder | wait_frame | 101830000010 | 1807158462 | 0 |
| quicktime | wait_frame | 111060000010 | 2466992837 | 8640 |
| directx | wait_frame | 111640000010 | 2467310992 | 0 |
| complete | wait_frame | 117400000010 | 2473468912 | 10 |
| prompt | wait_text | 127580000010 | 2714835779 | 0 |
| launcher | wait_frame | 129790000003 | 2718055288 | 0 |
| logo-film | wait_frame | 140290000003 | 3720055540 | 9820 |
| race-select | wait_frame | 156196200503 | 5145373847 | 12176 |
