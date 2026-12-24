# Star Wars: Force Commander (2000)

## Release and setup

Star Wars: Force Commander by LucasArts, the US release on two CDs
(`FORCE.EXE` launcher, `SETUP.INI` version v1.0). No later official
patch for this release is known.

`files.json` has the XXH3-128 of each disc's CUE sheet and BIN file, and
`mission.files.json` those and the installed game's.

- `--arg empty=DIR` is an empty folder, C:. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the CUE sheets of the
  discs, each with its BIN file beside it. D: has disc 1 from power-on.

## Scene: install

    python fixtures/run.py fixtures/star-wars-force-commander/install.plan.json \
        --setup install --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** the disc's launcher, `D:\FORCE.EXE`, from power-on
  on the built-in Windows 98 SE with a Voodoo3, at 150000 cycles. The
  plan clicks Install, accepts the licence, keeps the Minimum
  Installation (456 MB) in the default folder and starts copying. When
  the setup asks for CD 2 it puts disc 2 in and clicks Yes. It then
  keeps the Start menu shortcuts, declines the desktop shortcut and the
  readme, and clicks Finish without installing DirectX.
- **Shots:** each page of the setup, the request for CD 2, and the
  launcher at the end.
- **What it shows:** the setup reads which setup types each group of
  files belongs to from `SETUP.INI`'s `InstallSizeN = 0x07`, with
  GetPrivateProfileIntA. Where that reads `0x07` as 0, the setup copies
  no files, never asks for CD 2, and ends with "Couldn't load
  ...\Install\LecSetup.dll" (#3776). Where it reads 7, it copies the
  game and the launcher offers Start Game.

## Scene: mission

    python fixtures/run.py \
        fixtures/star-wars-force-commander/mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE --arg disc2=FILE

- `--arg game=DIR` is the C: drive as the install scene's run leaves it
  in its overlay, before the game's first start. The run writes to an
  overlay of its own.
- **What it runs:** the launcher from disc 1. The plan clicks Start Game
  at 20 s and skips the films with Escape at 45 and 50 s. Its click on
  Single Player at 60 s comes while the main menu is still sliding in,
  and opens nothing. It puts disc 2 in at 65 s, before the game looks for
  that disc, and clicks Single Player again. It makes a player named
  `player`, picks Campaign, skips the film and the loading screen's
  briefing, and closes the objectives at 133 s. The first mission, Desert
  Training, then plays its opening with the shuttle and the captain. At
  180 s the plan holds E for 3 s, which turns the camera to the right:
  the `forward-` pictures show the view after that turn. The tutorial
  asks for W, to move forward, so it stays at that step.
- **Setups:** 150000 cycles, from 2000-04-01 12:00:00, on a Voodoo3 with
  the built-in Windows 98 SE, a Pentium II and 128 MB. `voodoo3` draws
  in software, the same on every host. `voodoo3-opengl` draws on the
  host's GPU, as in play, and is the one to profile.
- **What it reaches:** the game's own renderer through Direct3D 7, with
  about 200 indexed draws a frame from vertex buffers, and MSVCRT's
  `__RTDynamicCast` for the material of nearly every draw. The class has
  12 bases, and the target is the eighth. A run to 200 s makes 2,648,088
  casts, counted from the `MSVCRT.__RTDynamicCast` lines of
  `emulator.log` and their "more" lines.
- **Limits:** the mission's first minute, with no fight. The pointer in
  the game's menus takes relative motion, so the plan pins it to the top
  left corner before each click. The screens move, so the input comes at
  fixed times.

### Results

Build: main at 042a5a6aa. One run from power-on, without the state cache,
with `voodoo3`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000010 | 6692201 | `5393e2864ea1e06286407bea5c24d3df` | `d04ac803ceb063b647f02edb8e8d302a` |
| 45000 | 45000000003 | 3175030148 | `764b45b122dea0cbc8ef4c1f9a80cfe9` | `59637a9d3b69ca23005e20aa8cc2a776` |
| 50000 | 50000000003 | 3919782541 | `9a624a88ba0cdbce317fb602fa8f0aba` | `4101f2b629cbe189af6f185b033640df` |
| 60000 | 60000000003 | 5322923582 | `8ae22dd4683964e202837203a5745fc4` | `2cf69951777dd9fc41ec5f2047cc6813` |
| 65000 | 65000000003 | 6052386364 | `5534e97cdc95e61cc1dbd8a233d34019` | `2d9f53f4e2385c2c28427ec5d7c72330` |
| 66000 | 66000000003 | 6198269912 | `606b0c7d474998fed99e807c7b5ee4bc` | `aaf76183c3ada4ef68be6c6cc68cdb3a` |
| 72000 | 72000000003 | 7073503545 | `cd43b3b9b06aa4f93884c75742374200` | `211b22e6b0a1a4922318edd5d97de346` |
| 77000 | 77000000003 | 7802834710 | `3f41c26bcf592706a8c489556515228b` | `8f1268ff95a29324e08a19ae15f01bd9` |
| 83000 | 83000000003 | 8678192748 | `2c973253499982ac8d94c95177b116a6` | `28ee718d6fadffd1fcccb3dde064b8c0` |
| 88000 | 88000000003 | 9407583870 | `5be0e147bea61fbbce032d9599b1a49a` | `6ab29f68fc6e019da715e53506067517` |
| 93000 | 93000000003 | 10137967002 | `67d5f6bc56339d642cff36d47ed7078e` | `7c773751fd790744106de3d405fe3b8c` |
| 103000 | 103000000003 | 11535732546 | `3d9af386b4eb41bef0a1894250c1fea0` | `965c67e87d158af994207c3513322900` |
| 113000 | 113000000003 | 13021192758 | `60fd826a0d7d5efd4668faefea690cd5` | `e71df1e15b06103eb737c3b26fe05195` |
| 133000 | 133000000003 | 15954227009 | `89c1163c1eceb60dcbe4f9dabda71630` | `2804262ba3d732d4edab3d6443c68e5c` |
| 140000 | 140000000003 | 16985061907 | `af9c3647f8c8084cd57ba0e529e7541f` | `e9b70a3c8349da1cda43059fd01acaaa` |
| 150000 | 150000000003 | 18457939101 | `b1ac74bd96f408e91fb257f38d45ae2f` | `736ebce5f594b0ce861805db810a3907` |
| 160000 | 160000000003 | 19931444041 | `a7e27b49bbc0f75abdaac556f253fa28` | `03b4ab9d4cede52db1544fbf76fa25dc` |
| 170000 | 170000000003 | 21404410318 | `a11be94329a0467c4a7920126990666f` | `7f22c96a2d283fb4109417d2d26b0bf0` |
| 180000 | 180000000003 | 22876259407 | `f8f96a6d47739e4cfda5a27f58d675f4` | `de7009ef51ae924846405b3d46cd3cb9` |
| 185000 | 185000000003 | 23611466459 | `a33c5ebaefa500474c580967cb84441d` | `43a6ef0dc9e480007697a27316f6c624` |
| 190000 | 190000000003 | 24346275987 | `e899f136eeb889750c9ad0980344afed` | `b55efa4536eab6ba6ffb1cd19c9ad567` |
| 200000 | 200000000003 | 25815844442 | `0089dd71b29f9694205d4ac24e197453` | `4155ec2d30b835ee68dd31c52937382c` |
