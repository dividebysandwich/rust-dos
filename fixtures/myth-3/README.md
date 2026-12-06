# Myth III: The Wolf Age (2001)

## Release and setup

The CD (1.0.2), installed with its setup, then FlyingFlip's 1.3.1
update. `files.json` has the XXH3-128 of `MYTH3.EXE`, the update's
`PLUGINS\ffPatch.tag`, the files in `preferences` (so both scenes start
with the same settings), the install's `REGISTRY.REG` and the disc.

- `--arg game=DIR` is the installed C: drive's folder, with `PROGRAM
  FILES\MUMBOJUMBO\MYTH III - THE WOLF AGE` and `REGISTRY.REG`. It is C:
  in the machine, with an overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

Both scenes use `toadforce.conf`: the built-in Windows 98 SE, a
ToadForce drawn in software (checked at every stop), `pentium_ii`, 128
MB, from 1995-04-11 12:34:56. The program finds no `QuickTime.qts`, and
its main menu is up by 20 s with no intro film.

## Scene: yursgrad-battle-450k

    python fixtures/run.py fixtures/myth-3/yursgrad-battle-450k.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MYTH3.EXE` from power-on. New Game at 50 s, OK at
  56 s (Defense of Yursgrad, the default difficulty), Enter at 96 s
  leaves the briefing. No unit gets an order: the mission runs from
  about 110 s, the first wave reaches the stone circle by 245 s, and
  units fight from 245 to 275 s.
- **Cycles:** 450000, where `cycles=auto` settles in this battle
  (450,000 to 670,000 in live runs of main at 42aaf952), so the game
  draws at about the rate a player gets. At 112500 it draws 4 to 8
  frames a second here.
- **What it reaches:** the battle through Direct3D on the ToadForce,
  with many units on screen. `video.toadforce.commands` counts 641,528
  draws and 119,422,436 primitives by 275 s.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000003 | 2328687817 | `6350da0347b066b6cb383c71f4464c39` | `7549030fcecbe6259c2fd45b5a2d6c61` |
| 50000 | 50000000003 | 3095085753 | `6350da0347b066b6cb383c71f4464c39` | `c89eeddd08e6d654a5fda83553c612ee` |
| 56000 | 56000000003 | 3551557918 | `d6af4aa2fa006089fa07c7a520e0e3fc` | `88f405ea091d82fe9ce34c9939720637` |
| 66000 | 66000000001 | 5248541423 | `76f3fa909275b07035620db68338d7b6` | `c74da19544d2843dadb8471de368b87e` |
| 96000 | 96000000001 | 17983017589 | `33c9cb9e2628f17d4cdf5d6fe01d1094` | `0b46bae09851d078486a899325d19b2a` |
| 116000 | 116000000001 | 26417651740 | `fd5543be3faa4a842e8ee533f5840339` | `4ba7f635936c5616060cf7dd558b9201` |
| 200000 | 200000000001 | 64107934860 | `8e9e714b91fa0cd7dace4cf23d5c1687` | `507539ba1510221b597f1f4f677c3bf5` |
| 230000 | 230000000001 | 77570847846 | `b0d06678edc13c19f8ed64c748149664` | `e6d3053a33e1d3dde2b916b66357fc35` |
| 245000 | 245000000001 | 84300036884 | `b6a6e060e5d910d48c9fa2dfbb670530` | `d6b04c4aacc26594c346894bed8bbda7` |
| 260000 | 260000000001 | 91029575647 | `f6deb27b75dd92c7078398f2bc13f2c0` | `755b95cfb8bdb7f3ba30b4cbe515c2e8` |
| 275000 | 275000000001 | 97760649604 | `f38e0d0d36e6544dab22bffcad3e6f7f` | `80bf42bf8753e26d239435b0a6ef4b20` |

## Scene: yursgrad-play

    python fixtures/run.py fixtures/myth-3/yursgrad-play.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MYTH3.EXE` from power-on, at 112500 cycles. New
  Game at 68 s, OK at 74.15 s (Defense of Yursgrad), Escape at 104.3 s,
  after which the briefing is up at 110 s, and Enter at 124.3 s, which
  leaves it. The mission then runs with no input, and its first units
  are on screen at 164.3 s, the last stop. A click is a move, the button
  down, 150 ms, and up. A key is held 300 ms.
- **What it reaches:** the start of the mission at the speed the earlier
  checks of the ToadForce used (#2247, #2346).
  `video.toadforce.commands` counts 83,812 draws by 164.3 s.
- **Limits:** the input is at fixed times, with no waits. The game shows
  no intro film on builds since 42aaf952, and Escape at its main menu
  quits it, so the plan sends nothing before New Game.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000003 | 1120121365 | `34d9386bb861b3ddc7212f96778c1f4d` | `a5792b925763bc9d851a1d0f92952d47` | 0 |
| 20000 | 20000000012 | 2013940128 | `6350da0347b066b6cb383c71f4464c39` | `f7cd559b9a66c1ce1464fb0c1b7da221` | 30584 |
| 30000 | 30000000003 | 2267101208 | `6350da0347b066b6cb383c71f4464c39` | `1bb1b706e416db17254f21d61dbddf47` | 32768 |
| 60000 | 60000000012 | 3034304905 | `6350da0347b066b6cb383c71f4464c39` | `6aa86d2b850f2944cddfa2b304f22eb1` | 32768 |
| 68000 | 68000000012 | 3237681653 | none | `060d43fc8b6daf4dcd422fa5ce03ddab` | 32768 |
| 72000 | 72000000003 | 3620886196 | `4ca6b010ccb0f02bdf7a763b105f5c6b` | `489f6777b1da47e71293a9d870ec2dd0` | 32768 |
| 74150 | 74150000012 | 3676680050 | none | `167c10f0c5b254f1d44ec1478b9ee415` | 32768 |
| 90000 | 90000000003 | 5155977209 | `76f3fa909275b07035620db68338d7b6` | `b0fc3935c0a6405b2531ea239a1d1c40` | 32768 |
| 104300 | 104300000003 | 6582456381 | none | `573b626bd51f501f35ea7136ebda9561` | 32004 |
| 110000 | 110000000003 | 7221960471 | `537f3bc13840fc778be207feab9ecb90` | `5c3e3d43cbf5fed9c782ac934055e937` | 32768 |
| 120000 | 120000000003 | 8343363447 | `3bc17e67a95229ec7c656c1463c233f4` | `6b83d95d291bbf7c65592b18a61a2456` | 32768 |
| 124300 | 124300000003 | 8825627851 | none | `ee16cc513ace3250c6dd52658ce8bf80` | 32768 |
| 130000 | 130000000003 | 9341623494 | `b51a10493295171c22c46cedc2200d9a` | `dd87df807f0e8d9d2aff9f048b238ff8` | 32509 |
| 145000 | 145000000003 | 11007371040 | `fd991e8f3b1a6ea9689e955b9e520be6` | `752a1636ecec6949fac8cfffb9f1d074` | 0 |
| 164300 | 164300000003 | 13152012851 | `92e2d079387c893ed4f87f4efc8a65b6` | `64a86116dfb8c5395e172990421013f0` | 9231 |
