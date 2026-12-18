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
