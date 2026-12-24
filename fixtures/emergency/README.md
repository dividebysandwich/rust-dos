# Emergency: Fighters for Life

The English CD of 1998, version 1.00 (the program's file version is
28.04.98), with no patch.

## Setup

- `disc` is the CUE sheet of the disc, with its raw BIN beside it.
- `installed` is C: from the built-in Windows 98 SE. Start with an empty
  writable folder and run the disc's setup, with the folder it suggests,
  `C:\Emergency`. Don't save a game there: the plan's Load window is empty,
  and `files.json` has the twelve saves as absent. The plan uses an overlay
  on this folder.

`REGISTRY.REG` isn't in `files.json`, since it also holds the built-in
Windows' own keys, which change from build to build.

## The first mission

    python fixtures/run.py fixtures/emergency/mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

The plan ends the opening film and the mission's film, reads the mission's
description on the map, looks at the accident and opens the options and the
Load window. BACK leads to the accident again, which it scrolls to the
left, and MAP to the map. The game draws in 2D through DirectDraw, 640x480
for the films and 800x600 for the rest, and prints its tips with GDI. It
doesn't scroll while a tip shows, so the plan closes each tip with the
right button first. The game reads the mouse about 20 times a second, so
the plan holds a button for 150 ms.

## Results

From power-on on main 68c2bb524, a Windows build with XXH3-128
`53f81b40afd726b632f933cf2974ae78`, the same in two runs.
Main 7f59f07dd meets every wait too, within a millisecond of these times.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000010 | 20962570 | `bbd4e6ad3c44d510b52d1cec7d3b2a3d` | `6278b54f29b852fe1b96385225be32bc` | 29490 |
| 30000 | 30000000010 | 20992959 | `98e7dcb100603b20cf15eddce621c360` | `6278b54f29b852fe1b96385225be32bc` | 13335 |
| menu+500 | 32320000003 | 100309677 | `c8028ece5140154c4b3cd9e355026003` | `96ff11a28c5ca39347753aa19727cdbd` | 9692 |
| order+500 | 34330000003 | 243218232 | `f719c39011194024f982be2c30f06d52` | `96ff11a28c5ca39347753aa19727cdbd` | 0 |
| mission-film+5000 | 40840000010 | 389292877 | `6d5c032b8b3a5b157a132da2615875ac` | `6278b54f29b852fe1b96385225be32bc` | 8264 |
| map-tip+500 | 44230000003 | 683661340 | `c9080b568fa3f15e50f6ec9f9054f08f` | `96ff11a28c5ca39347753aa19727cdbd` | 9601 |
| map+500 | 45150000003 | 813297405 | `2324a972f3da539808e6b4fa5a25111e` | `96ff11a28c5ca39347753aa19727cdbd` | 1785 |
| mission-info+500 | 49180000003 | 1378121421 | `cbb67d47b4a9cbf5fc6298a5b67f02a2` | `96ff11a28c5ca39347753aa19727cdbd` | 2141 |
| scene-tip+500 | 54080000003 | 1923237811 | `c2c9489e4bcd3867b34c6cd832b055c9` | `96ff11a28c5ca39347753aa19727cdbd` | 3094 |
| scene-tip+3000 | 56580000003 | 2277467497 | `4b5843d06652dc41b55c8f0567ee259b` | `96ff11a28c5ca39347753aa19727cdbd` | 2446 |
| options+500 | 57530001143 | 2412560998 | `fc861e24fe8b425e2aab2f26a7f8f4a8` | `96ff11a28c5ca39347753aa19727cdbd` | 19249 |
| load+500 | 58440000003 | 2541452626 | `8fecf9f53ff71a77d5f14d5db0316d20` | `96ff11a28c5ca39347753aa19727cdbd` | 19080 |
| options-again+500 | 59350000003 | 2670290348 | `984f3dc7336caf11ea3c5162a5cff5d9` | `96ff11a28c5ca39347753aa19727cdbd` | 2405 |
| back-tip+500 | 65120000003 | 3487555540 | `6d938fbbcad9e7b6af2dc930013329f7` | `96ff11a28c5ca39347753aa19727cdbd` | 19022 |
| back-tip+7000 | 71620000003 | 4408028446 | `ae68aae9164a356505f0ea64bb7212c8` | `96ff11a28c5ca39347753aa19727cdbd` | 2908 |
| map-again+500 | 75080000003 | 4750215742 | `c4e54f55640422743b58d2696407d5d8` | `96ff11a28c5ca39347753aa19727cdbd` | 18143 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 31820000003 | 28817103 | 1409 |
| order | wait_frame | 33830000003 | 168219352 | 1100 |
| mission-film | wait_mode | 35840000010 | 389281873 | 1100 |
| map-tip | wait_frame | 43730000003 | 612167164 | 2479 |
| map | wait_frame | 44650000003 | 742817640 | 10 |
| mission-info | wait_frame | 48680000003 | 1307641549 | 3120 |
| scene-tip | wait_frame | 53580000003 | 1851743635 | 3989 |
| options | wait_frame | 57030000003 | 2341541959 | 40 |
| load | wait_frame | 57940000003 | 2470731188 | 0 |
| options-again | wait_frame | 58850000003 | 2599568121 | 0 |
| back-tip | wait_frame | 64620000003 | 3416061362 | 4860 |
| map-again | wait_frame | 74580000003 | 4678721565 | 2549 |
