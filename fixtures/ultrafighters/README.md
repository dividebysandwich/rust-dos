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

- **What it runs:** `UltraFighter.exe` and its intro film with no
  input. From the stop at 110 s the plan waits for the main menu's
  picture (`wait_frame`, labelled `menu`, at most 60 s), which comes at
  115.7 s on the build below. Counted from that wait, it clicks SINGLE
  at +2 s, the first empty row at +6 s, types `Tester` and presses
  Enter at +8 s, clicks Confirm at +11 s, LEARN at +15 s, Go to at
  +19 s, the Air to Air training at +23 s, group B's right arrow at
  +28 s and Report to Launch Tube at +31 s. After that it sends no
  input. The stops go to +67 s, with clicks settled for 50 ms.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software, `pentium_ii`, the install as C: with an overlay, and the CD
  as D:. 150000 cycles, from 1998-12-01 12:00:00.
- **What it reaches:** the intro film through an AMMultiMediaStream,
  with its sound through the stream's default audio renderer, from
  between 5 and 10 s to the menu at 115.7 s; the pilot list at +6 s;
  the Learning Center; the Air-Air map at +28 s; the launch tube at
  +34 s; and the flight from +37 s, with the aircraft climbing with no
  input. The film's pictures count 1650 flips by 110 s
  (`activity.flips`).
- **Limits:** on a build without #3553 the game shows "Could not
  put_Volume" at the start of the film and waits there, so the wait for
  the menu times out and the run ends incomplete at 170 s. The scene has
  no fight.

### Results

Build: cc9f8a56 (#3553). A run of the committed files from a fresh copy,
from power-on, gave these results at every stop and the same wait. All
runs were on one PC. That doesn't show that they always repeat.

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
| menu+2000 | 117707000003 | 288815669 | `e094366c1f6d29cb1dd962196422d1ae` | `b125ae2354233535925d472ad792eb19` | 14379 |
| menu+6000 | 121707000003 | 796547528 | `bd8ff4d2836b7d31f62674f0d0048be2` | `fd852b47f9c5fc5e7d04bcfd3a5d9eb5` | 18618 |
| menu+8000 | 123707000003 | 1050151649 | none | `75fbd08dd5192b81aca1e6dfd4f2f95f` | 3852 |
| menu+11000 | 126707000003 | 1462501773 | `8689d35e5581a5c69d499f0972e94c0f` | `b41695542a6b9f190981d9df4d8eef65` | 5182 |
| menu+15000 | 130707000003 | 2001750604 | `90ef89b2cf8930bc885234f873476a63` | `dd19e6993eecfa4798e4f58f43e2901c` | 7306 |
| menu+19000 | 134707000003 | 2548849194 | `90d828ffbc544a3b625199ab90095dc1` | `6d9541873acf3f66a864c30b1c6b59b3` | 17703 |
| menu+23000 | 138707000003 | 3128476723 | `b5601b8ef157d9d4672cde664fea0bae` | `ae8aacf24c7b31b48c096c2099f5e3ae` | 15251 |
| menu+28000 | 143707000003 | 3870262032 | `baa4623143ad5678be4fc23c3a347c53` | `e4a478dd3800ade69e006b0c2e73be80` | 12660 |
| menu+31000 | 146707000003 | 4304624796 | `6b1e2bb6e5bdd2e5e8702cd52043f9b5` | `f67cd1b2656c5a655cd7485624984c34` | 13228 |
| menu+34000 | 149707000010 | 4535335198 | `22260c9651301cb3b27615d8a5a1f6f1` | `a5ff8833fe3fbfee57ed9cfb135a8beb` | 11896 |
| menu+37000 | 152707000003 | 4610629816 | `eb3577f29b60e89e9f918a05733c9ffb` | `f21535ed187a9666b30683332d07ce82` | 25710 |
| menu+40000 | 155707000010 | 4764709725 | `dc5d66d6ca11759c18f7d1ddbde6592b` | `ea98f0bed64ee31326cb9dd9143d6346` | 1985 |
| menu+43000 | 158707000010 | 4902224013 | `0fece370a211029eb06af0734739ba92` | `8d0a1f36caa2dea559d2e9e621fc975a` | 1987 |
| menu+46000 | 161707000003 | 4964297601 | `60ec3d355a748c6699825fa49c0c5316` | `d76bc0c308509daf05b35f98c45fbad2` | 1985 |
| menu+49000 | 164707000010 | 5022557536 | `ebcba34d9f73ad218a003476c84c7555` | `6b5f1fdf855301c1b3dc483aafde513d` | 1987 |
| menu+52000 | 167707000010 | 5078989247 | `79941d76c63515569e9d673ec5042186` | `2de4969cd0eb2448ce47fa5e398ae782` | 1985 |
| menu+55000 | 170707000010 | 5132014912 | `1188aa3254b7a06d803e127ef52ccb25` | `ea3b92a2c3763ab1cb071abd09ef1013` | 1989 |
| menu+58000 | 173707000003 | 5185184074 | `8eed360aee0d35133131e45eb082d960` | `e23a6b2a1bb1f87cd8c0dac9c5081373` | 1985 |
| menu+61000 | 176707000010 | 5274972877 | `15e2a2b64605b7bc7547b1baf07d6263` | `e5557c4446047776f6251d1ea46b1e83` | 1987 |
| menu+64000 | 179707000010 | 5377604189 | `debd66f8bc70a15d245fa64303b05510` | `bcbe4ae0cb22fb8a0acdc99b8a0c9b30` | 1969 |
| menu+67000 | 182707000010 | 5444591311 | `6e067e96a7739010c3fa411e5f287234` | `40e2ca718ba24cbffc0a74ae6ad6f7ee` | 1988 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 115707901383 | 2394818 | 5697 |

Main at 9175bc7a stays on the "Could not put_Volume" box: an audio peak
of 0 and no flips at every stop to 110 s, and the wait for the menu
times out.
