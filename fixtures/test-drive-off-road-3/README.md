# Test Drive: Off-Road 3 (1999)

## Release and setup

The CD, installed with its own InstallShield setup (the defaults) on the
built-in Windows 98 SE, on the machine of `voodoo3.conf`, where the game
was then started once. Its version is unknown. `files.json` has the
XXH3-128 of `TDOR3.exe`, of `sr.dll` and `srDD_Glide3x.dll` (the
SurRender engine and its Glide 3 driver), of SurRender's `srVP_*.dll`
(one for each kind of CPU), of `binkw32.dll` and `srEXT_BINK.dll` (the
intro films), of `tdor3.cfg` as the game wrote it at that first start
(its `Driver` section lists Glide3x first, which picks the built-in
GLIDE3X.DLL), of the install's `REGISTRY.REG`, and of the disc's CUE
sheet and its BIN.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Infogrames\Game` and `REGISTRY.REG`. It is C: in the machine,
  with an overlay.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:, with its
  audio tracks for the music.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
drawn in software (checked at every stop), `pentium_ii`, 128 MB,
150000 cycles, from 1999-11-01 12:00:00.

## Scene: glide-race

    python fixtures/run.py fixtures/test-drive-off-road-3/glide-race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `TDOR3.EXE` from power-on. The Bink intro films
  play until Esc at 30 s and 32 s. The main menu is up by 42 s: a click
  on Arcade, then three clicks on the check mark at the bottom right
  take the name entry, the track (Yosemite) and the vehicle (the
  Hummer) at 47, 52 and 56 s. The race starts with the camera's fly-in
  by 60 s, Up is held for 10 s from 68 s, and the last stop is at 84 s.
- **What it reaches:** the menus and the race at 640x480 through the
  built-in GLIDE3X.DLL. `video.voodoo.triangles` counts 343,681
  triangles by 60 s and 2,099,772 by 84 s. In the race the CD plays
  track 6 through MCI (`audio.cd`).
- **Limits:** the input is at fixed times, with no waits. The game's
  menu cursor runs a fifteenth of the mouse's height below the mouse
  (#3557), so the plan's clicks on the check mark at y 430 hit the
  button drawn at y 458. The menus are silent on main: the main menu
  names a song, but the CD plays track 1, the data track, and the peaks
  from 32 to 56 s are 0 (#3564). The plan doesn't name `audio.cd`, so
  `compare.py` doesn't compare the track: read it in the saved
  `/api/status` answers.

### Results

Build: main at 9175bc7a2. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15013049063 | 1003071826 | `f9d91f667b550394091f5ae69601fe7a` | `cf4668b87b1c6af706eaa6280ed295fb` | 32503 |
| 30000 | 30010526396 | 2543194540 | `83e9000d5a685efe52a02e3b4abae88d` | `95f6ff77674790661a9ca6cb5c14e234` | 32014 |
| 32000 | 32000000003 | 2841569287 | none | `999bda0dac4c48a341f8650f39b17365` | 22493 |
| 42000 | 42005171810 | 4061022382 | `4b709ae83c1f2d2fcbf240cf4ebf5e2e` | `e833494f05c64fc6692fa003d3894eb8` | 0 |
| 47000 | 47009891956 | 4125495211 | `192c1c68459164a9e3d0ae75c94495fd` | `5aded9115f323b5d11b7145fcc98cf1c` | 0 |
| 52000 | 52014612110 | 4209835209 | `bea989ab6b660c97db943c28843b9692` | `1e50de5f0dfb80825cfb8b762e9417c2` | 0 |
| 56000 | 56001705443 | 4508573966 | `166f71b97f74a437dbf11647b7b50545` | `5a5f0d5f7c7a3cb2dfeecc25b57297dd` | 0 |
| 60000 | 60005481903 | 5080588501 | `8127cb6a2ca47761b5415c86150e0d17` | `10c6d4ed778e86dcae9349417d850013` | 32423 |
| 64000 | 64000000003 | 5591609775 | `db933f7ae3aaab12699f2317d93d2d7b` | `7236bb95ada0456158d67b06caac411c` | 32768 |
| 68000 | 68000000003 | 6181568992 | `be355d9a457d41736e6d2fa2ad6c4d21` | `ca0c483a7d86ee548255a94111f2ddf6` | 32768 |
| 72000 | 72000000003 | 6737251723 | `51a435ede3af9ca444083ed2fd90932e` | `bb331a826590394379d90c2187b1a82d` | 28286 |
| 78000 | 78000000003 | 7450140308 | `bb224c5e80931ee8be00fa184d7260e1` | `920084dedfe7a1cee71caf4488283ee9` | 32768 |
| 84000 | 84000000003 | 8100781083 | `f22f0bec452d21a0534b635fc7d133cc` | `706e744dc84a4f36e8a75d57298ac2e1` | 32198 |
