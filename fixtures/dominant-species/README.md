# Dominant Species

## Release and setup

The 1998 release on one CD (Red Storm Entertainment), version 1.00,
installed by the CD's own setup on the built-in Windows 98 SE. No patch for
it is in the R2 patches bucket or on the CD. `files.json` gives the
XXH3-128 of the game's files on the hard disk and of the CD's CUE sheet and
images.

- `--arg installed=DIR` is the folder the setup installed to C:, with
  `PROGRA~1\REDSTO~1\DOMINA~1` and the `REGISTRY.REG` of the built-in
  Windows that ran the setup. It is C: in the machine, with an overlay.
- `--arg disc=CUE` is the CD's CUE sheet, in drive D:, in a folder that has
  nothing else than the sheet and its images.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo 3
drawn in software, a Pentium II and 128 MB, with `[autoexec]` starting the
game. 200000 cycles, from 1998-12-01 12:00:00. The game draws its 3D with
Direct3D at 640x480. The named answers are the running program and the
instruction count, and each stop saves the sound's peak.

## Scene: mission

    python fixtures/run.py fixtures/dominant-species/mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=CUE

- **What it runs:** the game from power-on. Escape skips the logos and the
  story. A double click on Campaign ("menu", 20 s) and one on New Game
  ("campaign") load the first mission, whose briefing is ready at 46 s.
  In the mission ("mission", 52 s) a click selects the hive, another makes
  a Gauph ("p2" to "p4"), and Kolme asks for it at the Fountain.
- **What it reaches:** the start of a program that imports RASAPI32.DLL,
  without calling it, Direct3D's textured and fogged triangles on the
  Voodoo 3, the game's fonts and menus over a 3D scene, and DirectSound.
- **Limits:** one mission's first half minute. It moves no creature,
  saves nothing, and hosts no multiplayer game, which is what calls
  RasEnumConnectionsA.
- **Results** (`compare.py --table`), of the commit that adds this scene.
  Two runs were identical. Without RASAPI32.DLL (407b0836c) the game ends
  at its start.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000005 | 16499484 | `a2a831265588cf5115518ace8105e82d` | `dc044c124c28a210c9a79b174f92bae7` | 17069 |
| 9000 | 9000000005 | 16539251 | `9a4151f4f03eb86c32eeea6b0c639f25` | `589f31dfa6fbde3ea942d99c2199749c` | 32640 |
| 20000 | 20000000005 | 1764764504 | `47ce8050165ad1e9cc158daf7f86e269` | `489f3b55621a88078a22d104e1899d0f` | 2565 |
| 24000 | 24000000000 | 2242832631 | `cc0e1a7cb82a5b884a2186f7aa51ef79` | `30f7efc1ca1e07e2d4a600487d72a0c3` | 32768 |
| 28000 | 28002210350 | 2602702754 | `13ad224ba337743429f8677465ab38fa` | `7abfacf513e966c62a3f0bdc78c4c5ec` | 32768 |
| 46000 | 46007635000 | 2774705008 | `fb80305095cda306e70e90f723eeea0e` | `f6424afaa24545b6a4bbde2e2b1a64c0` | 997 |
| 52000 | 52000000000 | 3431277934 | `bf533009e62654eab2fd878c7aaede5e` | `258f4556f6be21479f7677beeffe93be` | 13028 |
| 54000 | 54000000005 | 3622273834 | `5238394b7c765116c04cf4408f5ad6ab` | `1c3e4b74782972782284c8b95b8a29b8` | 605 |
| 56000 | 56000000005 | 3813581279 | `9dd23b649861c396af54db49d7921d17` | `d7ac31fdffb364c5b9e409457a3c453a` | 18998 |
| 58000 | 58002073740 | 4060258518 | `8210143a2267fdc2d657feb58713d95c` | `61a6d832c2144b61abeeaa9abad81d77` | 4469 |
| 66000 | 66000000000 | 5002480011 | `389776781dabbcd0a91867952c7c4551` | `f27abf59045d518258ac0da4cfd07f3e` | 15418 |
| 74000 | 74000000005 | 5774619698 | `8c27c8bf779e3b99f512e59a983f0892` | `86216d01b71634a6ae536c2d3bb7a93e` | 997 |
| 82000 | 82000000000 | 6545271297 | `8ae4bf8cbf7cb57fc8ef434714a80b62` | `fd79e65e2bdc4eedac814027debec58a` | 959 |
