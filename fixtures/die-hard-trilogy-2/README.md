# Die Hard Trilogy 2: Viva Las Vegas (2000)

## Release and setup

The US CD (Fox Interactive, 2000, `ReadMe.txt` "1.0/US"), as a CUE
sheet and its image. The scene installs the game itself, so it needs no
installed copy: C: starts as an empty folder.

- `--arg drive=DIR` is an empty folder. It is C: in the machine, with an
  overlay, and the built-in Windows writes its files there.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. The runner
  refuses a CUE sheet with a subchannel file beside it, so the sheet and
  its image sit in a folder of their own.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE with an
800x600 desktop, a Voodoo3 drawn in software (checked at every stop),
`pentium_ii`, 128 MB, 200000 cycles, from 2000-06-01 12:00:00.

## Scene: intro

    python fixtures/run.py fixtures/die-hard-trilogy-2/intro.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg drive=DIR --arg disc=FILE

- **What it runs:** `SPLASH.EXE` from the disc, from power-on. It
  clicks Install at 45 s, No for DirectX at 60 s, Yes for Windows Media
  Player at 75 s, OK in its setup at 100 s and on its last dialog at
  130 s, and OK on "Installation Complete" at 145 s. The game's
  configuration opens with "3Dfx Glide" picked: OK at 155 s, then Run
  at 165 s. The game opens Glide at 640x480 through the built-in
  GLIDE3X.DLL: the screen is black at 185 s, the intro film shows by
  200 s, the main menu is up at 230 s, and the attract films follow it.
  Esc at 300 s goes back to the menu (305 and 315 s), and the attract
  films start again by 330 s.
- **What it reaches:** Glide 3 with the vertex layout set before
  `grSstWinOpen` (#4158). `video.voodoo.triangles` is in the answers.
- **Limits:** the input is at fixed times, with no waits.
- **Main before #4158's fix** draws nothing in Glide: every shot from
  185 s on is black, and `video.voodoo.triangles` stays 0.

### Results

Build: the branch of #4158 at 193885afa. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 45000 | 45000000005 | 129083 | `1a2c850706a721a35555704900a75d49` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 60000 | 60000000005 | 166270 | `3402b8d819d38ee74357acd1e1ace16e` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 75000 | 75000000005 | 202375 | `60b553128ac32e778b4c9f960925a9c4` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 100000 | 100000000005 | 221581785 | `3309cb4109cbf30e32301773b6a41273` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 130000 | 130000000005 | 229875780 | `cfbd9891a4d6d9ff82ae23c3cb2cc403` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 145000 | 145000000005 | 229940543 | `d51def6148d5310d1856196ce1b7e693` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 155000 | 155000000005 | 230005322 | `c541f1a6a4bf09a8574e69313a393d45` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 165000 | 165000000005 | 230051908 | `3e279f10cd8ce892b669bdae653759ff` | `1f80bcb8f72bdd5532570cad1d9758f0` | 0 |
| 185000 | 185000000005 | 316255285 | `b51a10493295171c22c46cedc2200d9a` | `3d6315e3d666aa2b4a45038cbf9a49cb` | 0 |
| 200000 | 200000000005 | 388965989 | `4f8aa14b64af09635b9d1b6ac699dcb4` | `7de9ea011f560822fa08d2567f2dda38` | 0 |
| 215000 | 215000000005 | 454026621 | `140c911597cd819f6cfb1378cd5d5c08` | `848b5e06c2ab5b9dc558a3a96aa494b2` | 0 |
| 230000 | 230000000000 | 765220754 | `27791844765c36e32d027b13199fb0bd` | `b841c14d1e82e6700531e563eb3cddab` | 17699 |
| 245000 | 245013297975 | 1305969140 | `1e363a37c4133d96d8ced6b71ed9541b` | `753ff8e5de6d9d5a0e396e656fa7ca6f` | 0 |
| 260000 | 260000000005 | 1505614390 | `04b54f76a2a0c03135fc86a9b7ca14be` | `e0864f1fd34e0a2e4443add4949de422` | 0 |
| 275000 | 275000002590 | 1571105061 | `e44a1ee7f1150ccc9bca29384ae59ec3` | `79fc8a130f2189ba6494cf20cb08a4e7` | 0 |
| 290000 | 290000000005 | 1635753042 | `e23238cfa24ffc487a7258db3e3d9563` | `f309851b86dd865a2ee7f1f8cde28717` | 0 |
| 300000 | 300000000005 | 1679126798 | `7d1983609e220c15a6469a1cce2c156d` | `6e989f29ef2067773a521b959e7e7190` | 0 |
| 305000 | 305003208145 | 1856749713 | `51d9e5ce6d571de41595d8cbe69d9b49` | `03553ac786220a280d81d93b464e2867` | 17699 |
| 315000 | 315012648450 | 2224181967 | `db6e7d167dd7266fead75537c47abb23` | `3333ebbbfe3a7765f3037ab7f92b319a` | 0 |
| 330000 | 330000000005 | 2675966560 | `bcb22f35c1472a581512c64381c7054b` | `21fc3f7fec36615f24114f76ec942464` | 0 |
| 345000 | 345000000005 | 2740467211 | `a437a32f968615b575b3a8f76ad1e40b` | `758f3c54e82c209beae2a8ee639b39fa` | 0 |
