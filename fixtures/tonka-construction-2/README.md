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

## Results

On `1ad5abebced46015c9d3a348d9f15167fd4bdf69`, from `desert-start`
to `desert-end`, the game ran 1,451,898,593 instructions. The emulator
counted 18,975,970 Win32 calls, traced 18,921,968 and read the caller
18,764,586 times. No call had an open file mapping. The collapsed
`[W32]` log shows repeated calls to `KERNEL32.GetTickCount` at
`00481E6E` (#4243). The totals cover all Win32 calls. Idle skip made
44 proofs and skipped 3,691,816 instructions in the same ten seconds.

These are the XXH3-128 hashes of the pictures and named answers from
`compare.py --table`. Audio peaks cover the interval since the preceding
stop or the startup pause.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000003 | 142976260 | `3b03029607177f066721bbbb3a66938f` | `5113db35f16c7f661a0705e8979f8465` | 30719 |
| sign-in+200 | 81690000003 | 11701118046 | `68bd3a34ee6339a4d2f63210e178307d` | `945d90abf01db227a5c731655470136b` | 32768 |
| map+1000 | 84864000003 | 12157086169 | `df0c03a1bb24cb0ae7ad3b36d59d4842` | `1d8e9d266b8b6fd97b08f7790baa20b9` | 19265 |
| desert-missions+700 | 86024000003 | 12322270255 | `fb29039beff645eaee7878a7bd04b259` | `0224557d0dde8805c7474aa836fd2b70` | 17907 |
| desert-missions+7700 | 93024000003 | 13335216891 | `54380cdaafba242e13fe49f4ddc82e35` | `6326240c9a4a4844309f70891e0dabb9` | 20179 |
| desert-missions+17700 | 103024000003 | 14787115484 | `c5b72a4667ffcbd29e30dbf80ba56a5c` | `a57174acb5b0eba3bc9e807a56c4b53b` | 20890 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| sign-in | wait_frame | 81490000003 | 11672052214 | 80480 |
| map | wait_frame | 83864092670 | 12011912220 | 1644 |
| desert-missions | wait_frame | 85324150963 | 12217335790 | 354 |
