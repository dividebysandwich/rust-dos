# Tonka Construction 2

The Hasbro Interactive 1999 CD has volume label `TC2`. The version of
`TCII.EXE` is unknown. This run uses the disc release without patches.

## Setup

Start with an empty C: and the CD in D: on built-in Windows 98 SE.
Run `D:\SETUP.EXE`, keep the default installation folder and skip
registration. DirectX setup found a newer version already installed.
Quit after installation, before starting the game or making a profile.

Pass the root of that C: as `game`, including `REGISTRY.REG` and the
installed Windows files. Pass the original ISO as `disc`. The runner
copies C: for each run and mounts D: read-only. Keep the two inputs and
the existing scratch directory outside the checkout.

```sh
python fixtures/run.py fixtures/tonka-construction-2/desert.plan.json \
  --setup win98se --exe "$EXE" --work "$WORK" --name desert \
  --arg game="$GAME" --arg disc="$DISC"
python fixtures/compare.py --table "$WORK/desert"
```

## Desert

The plan starts from power-on at 150000 cycles, with the clock set to
1999-10-01 12:00:00. It uses a Pentium II, 128 MiB of RAM, Voodoo3 in
software and an 800x600 Windows 98 SE desktop. The game runs at 640x480
in 256 colours.

After the films, sign in as `replay`, pick the Desert on the map and
open the upper-left mission. The plan waits for each screen before
clicking. The map animates, so its wait uses the first full map frame.
The plan sends no further input after the mission click. The last two
stops come 7 and 17 emulated seconds after sending that click.

The game draws the desert's layout by lot, such as its roads and signs,
and the lot depends on the emulated moment at which the game starts. One
build shows a sign and a second road or not, as a `DIR` typed before the
game's start delays it. When the wait for the missions, which lie over the
desert, isn't met, look first whether the game drew another layout. The
plan then needs a new hash.

## Results

On `1ad5abebced46015c9d3a348d9f15167fd4bdf69`, from `desert-start`
to `desert-end`, the game ran 1,451,898,593 instructions. The emulator
counted 18,975,970 Win32 calls, traced 18,921,968 and read the caller
18,764,586 times. No call had an open file mapping. The collapsed
`[W32]` log shows repeated calls to `KERNEL32.GetTickCount` at
`00481E6E` (#4243). The totals cover all Win32 calls. Idle skip made
44 proofs and skipped 3,691,816 instructions in the same ten seconds.

The tables are from main at 406af278a. These are the XXH3-128 hashes of
the pictures and named answers from `compare.py --table`. Audio peaks
cover the interval since the preceding stop or the startup pause.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000003 | 140276493 | `3b03029607177f066721bbbb3a66938f` | `1543261ab5218c1ddaabc0bfac6785a6` | 30609 |
| sign-in+200 | 81730000003 | 11649289622 | `68bd3a34ee6339a4d2f63210e178307d` | `17b1ca7bd8d7cc3952888b5d4a67817d` | 32768 |
| map+1000 | 84894000003 | 12099543190 | `df0c03a1bb24cb0ae7ad3b36d59d4842` | `d6fe0945e47f7a7f21c5769b6455cf8f` | 19293 |
| desert-missions+700 | 86120000003 | 12265443990 | `86e887a97693d6f7c3ce4ced1791cf2f` | `8eee166e8c63fab21d1b02a7398ebebd` | 17826 |
| desert-missions+7700 | 93120000003 | 13285138166 | `1586f4854e806dc76cfa73f56ca11dc1` | `d0dc4bb90557b7046cfd9653162025a2` | 20643 |
| desert-missions+17700 | 103120000003 | 14744847779 | `549a2cdefa3559513e85b7e7d8884c1b` | `84beb110d1ef91180688776c83930185` | 21387 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| sign-in | wait_frame | 81530000003 | 11620223790 | 80520 |
| map | wait_frame | 83894077116 | 11955266706 | 1634 |
| desert-missions | wait_frame | 85420000003 | 12160635712 | 420 |
