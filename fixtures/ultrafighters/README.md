# UltraFighters (1998)

## Release and setup

The i-Magic CD (an ISO 9660 image), installed with its `SETUP.EXE` on
the built-in Windows 98 SE, with the DirectX Media runtime the setup
offers. The game's exact version is unknown. The XXH3-128 of its program
and of the disc image are in `files.json`. Nothing else in the install
is, and that includes the game's settings and the registry, so another
install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `I-Magic\Ultrafighters` in it.
- `--arg disc=FILE` is the image of the CD, which is D:.

The image this scene was made with has two damaged files:
`Models\Dragon.mdl` and `Models\F86.mdl` hold other models' data, so
the game stops in any flight with one of those two aircraft. The plan
changes the Air-Air training's group B from the Dragon to the Wolfbat
for that reason.

## Scene: training-flight

    python fixtures/run.py \
        fixtures/ultrafighters/training-flight.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `UltraFighter.exe`, its intro film with no input to
  120 s, then the main menu. The plan clicks SINGLE at 120 s, the first
  empty row at 124 s, types `Tester` and presses Enter at 126 s, clicks
  Confirm at 129 s, LEARN at 133 s, Go to at 137 s, the Air to Air
  training at 141 s, group B's right arrow at 146 s and Report to
  Launch Tube at 149 s. After that it sends no input. The stops go to
  185 s, with clicks settled for 50 ms.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software, `pentium_ii`, the install as C: with an overlay, and the CD
  as D:. 150000 cycles, from 1998-12-01 12:00:00.
- **What it reaches:** the intro film through an AMMultiMediaStream,
  with its sound through the stream's default audio renderer, from
  between 5 and 10 s to between 110 and 120 s; the main menu at 120 s; the pilot list at 124 s; the
  Learning Center; the Air-Air map at 146 s; the launch tube at 152 s;
  and the flight from 155 s, with the aircraft climbing with no input.
  The film's pictures count 1650 flips by 110 s
  (`activity.flips`).
- **Limits:** on a build without #3553 the game shows "Could not
  put_Volume" at the start of the film and waits there, so none of the
  input reaches what the plan expects. The scene has no fight.

### Results

Build: cc9f8a56 (#3553). The stops to 149 s gave the same results in
two other runs of that build with plans that share those stops; only the
audio peak of a stop that follows a stop the other plan doesn't have
differs. All runs were on one PC. That doesn't show that they always
repeat.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000010 | 375885 | `6e58342cc4a80984fd6f410d92a8b4e2` | `a9c306f0a994edbe3904d113d6e783f9` | 11906 |
| 20000 | 20000000010 | 563447 | `b00b657be384a77e499b37261f4b3fdc` | `04c0f30c8c752d081e8058ae542ce5a0` | 22998 |
| 30000 | 30000000010 | 751007 | `329bbbc213929b60e9f9dfb09d91a84f` | `5259fbefb24b9235354d028309dc9388` | 32768 |
| 40000 | 40000000010 | 938567 | `d5a996276a0168c573e52ffe06d2bcff` | `eddce93544214d047d14b0b999174f6e` | 32512 |
| 50000 | 50000000010 | 1126129 | `d48cb570cbe43149235a6778fff6e65b` | `bc649ca626e16c5ef98bbb3c75ff55ad` | 32767 |
| 60000 | 60000000010 | 1313691 | `513a5d99338b6ea836f799eeeef3a9ce` | `00e901f19777f33a6f9e558515fc7ed7` | 26099 |
| 70000 | 70000000010 | 1501253 | `fac9a6779f57bb3dde4b640a57826db1` | `aec4a90dc88c8970620e9c4bad910547` | 32768 |
| 90000 | 90000000010 | 1876373 | `983ebfbb01657769db38057e0d687a77` | `e03e0c5c65f244ee334492a25a950adf` | 32767 |
| 110000 | 110000000010 | 2251497 | `757479d25ef95eeffe6fb9f4ad6bebcd` | `ce1bf1ec9a232233d32a36f274148020` | 32768 |
| 120000 | 120000000003 | 632761077 | `e094366c1f6d29cb1dd962196422d1ae` | `b125ae2354233535925d472ad792eb19` | 14379 |
| 124000 | 124000000003 | 1140478212 | `bd8ff4d2836b7d31f62674f0d0048be2` | `fd852b47f9c5fc5e7d04bcfd3a5d9eb5` | 15349 |
| 126000 | 126000000003 | 1394088669 | none | `75fbd08dd5192b81aca1e6dfd4f2f95f` | 5182 |
| 129000 | 129000000003 | 1806438777 | `8689d35e5581a5c69d499f0972e94c0f` | `b41695542a6b9f190981d9df4d8eef65` | 4950 |
| 133000 | 133000000003 | 2345679760 | `90ef89b2cf8930bc885234f873476a63` | `dd19e6993eecfa4798e4f58f43e2901c` | 6538 |
| 137000 | 137000000003 | 2892775570 | `90d828ffbc544a3b625199ab90095dc1` | `6d9541873acf3f66a864c30b1c6b59b3` | 16354 |
| 141000 | 141000000003 | 3472411001 | `b5601b8ef157d9d4672cde664fea0bae` | `ae8aacf24c7b31b48c096c2099f5e3ae` | 13025 |
| 146000 | 146000000003 | 4214193682 | `baa4623143ad5678be4fc23c3a347c53` | `e4a478dd3800ade69e006b0c2e73be80` | 12828 |
| 149000 | 149000000003 | 4648559796 | `6b1e2bb6e5bdd2e5e8702cd52043f9b5` | `f67cd1b2656c5a655cd7485624984c34` | 11995 |
| 152000 | 152000000010 | 4880308867 | `22260c9651301cb3b27615d8a5a1f6f1` | `a5ff8833fe3fbfee57ed9cfb135a8beb` | 11896 |
| 155000 | 155000000010 | 4955186375 | `8425ad7ead01e4b1167750356f579e6c` | `98c916c2d18a3bee0196a78406d90f5a` | 25710 |
| 158000 | 158000000003 | 5109388359 | `7afa4e3f28c005a286e9963a6620cd7c` | `eaae9fa8b3a1b683df24a6a1b7af3974` | 1985 |
| 161000 | 161000000010 | 5247317626 | `54ae39c592832c2ec1c446e9dd1b3462` | `6eacf3a4aef089a7d514f5fc5de0e57d` | 1989 |
| 164000 | 164000000010 | 5309375282 | `2568b4aabeef3e44d016dc2d625f2fb1` | `8bf5e1e9ff1914d64a1f7bb2b5d2682e` | 1985 |
| 167000 | 167000000010 | 5367367891 | `94e4f3ac9ee466a3f680f9be338a52ec` | `660b2d7504d04837ea4db6d070351099` | 1987 |
| 170000 | 170000000010 | 5424064762 | `2bea7233981793af3a2e9a4b776240cb` | `b63e9f2b7f1a6b4069eec5e58aaf007d` | 1986 |
| 173000 | 173000000010 | 5477077880 | `463f1edc968ebf2db37e6152ae3af121` | `0d901bd4794e269f86c0ff439e8213ca` | 1987 |
| 176000 | 176000000010 | 5530058382 | `d93367a53800908f10611c2bd019dc00` | `07ed7df794e386ba480193b619a4035a` | 1985 |
| 179000 | 179000000003 | 5619436648 | `b57d3d275465e7991d378f2c1ed67e86` | `f416c9eed4b05d54b01f25b438fc3788` | 1987 |
| 182000 | 182000000010 | 5722608351 | `07febd4df52a251751ce13ab76520efa` | `9bd4ae80765585e126e3147eb587efe1` | 1970 |
| 185000 | 185000000010 | 5789597836 | `d20af990fa7aff5d2560d9af08c567e1` | `ded5bf33cd357cfc89f4452482d46abc` | 1989 |

Main at 9175bc7a stays on the "Could not put_Volume" box at every
stop: an audio peak of 0, no flips, and 464,886 instructions by 120 s.
