# Project IGI: I'm Going In (2000)

## Release and setup

The European rerelease CD (En, Fr, De, Es, It), installed with its own
setup on the built-in Windows 98 SE, with the game's graphics setting at
640x480x16. The game's version is unknown. `files.json` has the XXH3-128
of `IGI.exe`, the install's `REGISTRY.REG` and the disc.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Eidos Interactive\Project IGI` and `REGISTRY.REG`. It is C: in
  the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

The game reads the mouse through DirectInput, which takes motion only,
so the plans move the pointer by relative steps from where it starts and
hold the button 200 ms. Both scenes run 150000 cycles from 2000-12-01
12:00:00, on `pentium_ii` with 128 MB.

## Scene: m1-play-800

    python fixtures/run.py fixtures/project-igi/m1-play-800.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `IGI.EXE` from power-on. Eleven clicks from 8.5 s to
  25.5 s go through Configuration and Graphics, where the resolution
  goes to 800x600x16, back to the main menu, then Play Project IGI, and
  OK in Select Mission, where Trainyard is already chosen. The intro
  film plays, then the mission, with no input to 200 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop).
- **What it reaches:** the menus at 640x480, the mission's loading
  screen at 800x600 at 34 s, the intro film, and mission 1 at the start,
  with the fence and the watchtower in view, at 200 s. The game draws
  through Direct3D on the Voodoo3: `video.voodoo.triangles` counts
  1,328,782 triangles in the menus by 25.5 s and 38,127,432 by 200 s.
- **Limits:** the input is at fixed times, with no waits. The player
  gets no input in the mission.

### Results

Build: the branch of #5507 at 80caaeda8 (XXH3-128 of the program
`6a9f2b9d3a72a1f2ac9b49cae7a75a83`). One run, from power-on. The game
offers 720x480 and 720x576 between 640x480 and 800x600 there, so the plan
clicks the arrow three times instead of once.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 7000 | 7000000003 | 1042822049 | `9535d0d4eb7cb4afd5e1ac4bada8d844` | `786961e42eba53c7422225719c70b769` | 32768 |
| 8000 | 8000000003 | 1192754033 | none | `5c38db7b381ff667c52b7e6474a4ce10` | 31649 |
| 8500 | 8500000003 | 1267526067 | none | `776f20b40115065750044ff8b0820eca` | 31643 |
| 8700 | 8700000003 | 1297198210 | none | `2fe51fba85580558225d392058fe7a60` | 27939 |
| 10000 | 10000000003 | 1482681949 | `d66a074f6a3c47eed261b7759ef04326` | `483fe57ff12a4297e08c433ee6036fde` | 23164 |
| 11500 | 11500000003 | 1678899956 | none | `b139232d5d6da96b5591110489d9e076` | 20641 |
| 12000 | 12000000003 | 1740058296 | none | `00fbe2cfd22302b7b4e5c93be93049df` | 9694 |
| 12200 | 12200000003 | 1763926799 | none | `99eb443d27f2261d552d6618bf7a45fc` | 7100 |
| 13500 | 13500000003 | 1910792184 | none | `827245f32e0ec3004e0ced55f5031a50` | 31647 |
| 14000 | 14000000003 | 1963459562 | none | `85a9a891cbed7cd59588cc4253b59e90` | 22920 |
| 14200 | 14200000003 | 1983930290 | none | `873ec0295e35b1feb68a038d94abb873` | 16812 |
| 15500 | 15500000003 | 2108690792 | `4cb2848d35a0efb6448f8eff26981715` | `142432350ef2f8f28f4f3040a03cb420` | 23571 |
| 16000 | 16000000003 | 2152872907 | none | `35d8947082971460bcdf7c49dfe1e808` | 15504 |
| 16200 | 16200000003 | 2169950774 | none | `072ecf648be89ccd774092e33ff7bfb7` | 9017 |
| 17500 | 17500000003 | 2272684546 | `54b888b51c9f1025e8f1b6c3ad0d861e` | `00e26099bb36b4741c2a40bd4b603542` | 31657 |
| 18000 | 18000000010 | 2308446510 | none | `ad4b5451a125bb6bed5553e0e4942efd` | 32768 |
| 18200 | 18200000010 | 2322165252 | none | `231a4a3323d5fa49d550dbe449501c6c` | 26539 |
| 18400 | 18400000010 | 2335546981 | none | `f16e0e147a729bae721a6137e1b6d3d0` | 24986 |
| 18500 | 18500000010 | 2342109125 | none | `7ef6456d1c6411e5df492c632345f584` | 20473 |
| 18700 | 18700000010 | 2354980882 | none | `2b57b9ecf603192d375c0d0fca45b5a8` | 23075 |
| 18800 | 18800000010 | 2361287798 | none | `23e2cfbc73361d1f33beead968acf019` | 20983 |
| 19000 | 19000000010 | 2373650118 | `fe3eb09c5c7fd27fe240535eb420e35a` | `7b963af205e85a5660978d76064bc17f` | 17793 |
| 19500 | 19500000010 | 2403064903 | none | `0dc6affa72156bafc6fae64a00f76bf8` | 17295 |
| 19700 | 19700000010 | 2414235238 | none | `de5f03771cd39abb67a0ed940867e533` | 19282 |
| 21000 | 21000000010 | 2478449391 | `bb81badb9cad425ffb23b6f8109013ea` | `b3dbbf126946744243a010fbb7b25c24` | 32768 |
| 21500 | 21500000010 | 2499340750 | none | `7c6b49f17b253869fa98d32ab620b920` | 11644 |
| 21700 | 21700000010 | 2507102612 | none | `094d21b579eee08bc1e41e53849e3608` | 8009 |
| 23000 | 23000000010 | 2549206101 | none | `0c0db0a10440240aeed1966018e7fc63` | 32768 |
| 23500 | 23500000010 | 2561620968 | none | `21552030d2535581725b481455e8ef51` | 25194 |
| 23700 | 23700000010 | 2566047370 | none | `22bc22f6b5d73ff1c2d789796dc7d4e5` | 18495 |
| 25000 | 25000000010 | 2591755465 | `2bb74b8595757cef1f795b09ea9ed2aa` | `d4a90c7847cae372d2cb66ed0e869399` | 24537 |
| 25500 | 25500000010 | 2601427642 | none | `296105df51a03d9ad4740b23a4a31e3b` | 19601 |
| 25700 | 25700000010 | 2605312840 | none | `2b77092bd056d086eafc3835ec0b071e` | 12652 |
| 34000 | 34000000003 | 3776911902 | `9fa323738243b3f9db34e14d8990198a` | `0a250bf37e6e19b6a5eaf785e368aea6` | 29772 |
| 60000 | 60000000003 | 7669197061 | `c07a7094e167a461065e4fc01bc263bb` | `6258fb33f28464fb4d50a00f0dc15d51` | 32768 |
| 120000 | 120000000003 | 16658768052 | `0a56dfc1a32672e694cf055b739b62c1` | `ec5f5deaa5328e09fe241f56ce609665` | 32768 |
| 135000 | 135000000003 | 18905352448 | `fc2a614acc745bc9d3d195b5f280cc1b` | `3df49a9d2d29a5a5c75a465888fb90fb` | 27427 |
| 200000 | 200000000003 | 28634156461 | `2081208560a6c61d787a3a13cdea89e4` | `3fb457f0d37cf85e22f5c1143a1ceedd` | 32768 |

## Scene: m1-play-tf

    python fixtures/run.py fixtures/project-igi/m1-play-tf.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `IGI.EXE` from power-on. Play Project IGI at 9.5 s,
  OK in Select Mission (Trainyard is already chosen) at 12.5 s, the
  intro film, then the mission with no input to 190 s. The game offers
  only 640x480 on this card.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop).
- **What it reaches:** the menus, the intro film and mission 1 at the
  start at 190 s, all at 640x480, through Direct3D on the ToadForce:
  `video.toadforce.commands` counts 3,302,947 draws by 190 s.
- **Limits:** the input is at fixed times, with no waits. The player
  gets no input in the mission.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 7000 | 7000000003 | 1042834438 | `4a9cc4d018f46f5ffd2be953b65cffb4` | `3cdd7f5aef6f79d72bff203d62a79c39` | 32768 |
| 9000 | 9000000003 | 1342698525 | `14b8070233c4b6ac9252724504311be1` | `fcfd9b7a9692c48cd70c7db27cd0f4d4` | 31649 |
| 9500 | 9500000003 | 1417664916 | none | `e762f9db4bd73b7d367974cdcad20975` | 17514 |
| 9700 | 9700000003 | 1447651436 | none | `733b7e5ea0bbd84783cc7662c01f3ece` | 14000 |
| 12000 | 12000000003 | 1792444131 | `da1be18d7120b8b31bb04d55d0dcc525` | `556056a559eac9f4681687a6f7c0557a` | 20641 |
| 12500 | 12500000003 | 1867398248 | none | `6c034f86482e172874965b11fc2c07bd` | 31647 |
| 12700 | 12700000003 | 1897380004 | none | `b1f100233dbdb75aaec4cf1e46f83cf9` | 31642 |
| 15000 | 15000000003 | 2233418944 | `458e6506ae22e8951b6574a271124fba` | `1755a51515af202fcf202225dd13d8c7` | 32768 |
| 22000 | 22000000003 | 3262250128 | `856399e1fbeec190f622cf7f0a8d6f84` | `40b780a58b3cefc38830750eadac3d41` | 0 |
| 40000 | 40000000003 | 5958746231 | `6eea86d576f14047f05027367bdb35a3` | `cd0ed070e070bf684027e9f75cac5c99` | 32768 |
| 100000 | 100000000003 | 14948301099 | `15933567b3160e5959af5eccf5331009` | `50f263814767422e5b8cc9ab3b05c70a` | 32768 |
| 125000 | 125000000003 | 18692419680 | `f8e616730351890a19a428dd75dba4a8` | `5b4e3978ec3f8ab65006d508a949ad6f` | 32173 |
| 190000 | 190000000003 | 28420290197 | `0dbef66d3f619ce439c4a1623427547b` | `e126770228ab43a60f45fcd15f26bf02` | 32768 |
