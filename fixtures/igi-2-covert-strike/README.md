# IGI 2: Covert Strike (2003)

## Release and setup

The retail CD release in Mastertronic's budget edition (two discs, the
game's `igi2.exe` of 31 Jan 2003, version unknown, no patch found on the
discs; the disc's `PATCHES` folder holds only a readme and a link).
Disc 1 is protected by SafeDisc 2.80, which needs the rip's
`(Track 0).bin` beside the CUE sheet (#4793). `files.json` has the
XXH3-128 of the program, the libraries beside it and Disc 1's CUE sheet
and both of its data files.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay, after the disc's own setup ran there: from Disc 1's
  autorun program (`SETUP.NOW.EXE`), "install game", the CD key from the
  manual, the default folder `C:\Program Files\Codemasters\IGI 2`,
  Disc 2 when the setup asks for it and Disc 1 again for its last step,
  with the desktop shortcut and without the readme and GameSpy Arcade.
  The setup offers no DirectX install. The registry
  (`C:\REGISTRY.REG`) holds what the setup wrote, the key included, so
  it isn't listed in `files.json`.
- `--arg disc1=FILE` is Disc 1's CUE sheet. The game checks the disc at
  start.

## Scene: mission

    python fixtures/run.py fixtures/igi-2-covert-strike/mission.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=CUE --limit 3000

- **What it runs:** `IGI2.EXE` from `[autoexec]`, from its `pc` folder
  as the setup's shortcut does. Enter at 40 s (Play IGI2 in the main
  menu) and at 45 s (Infiltration, the first mission, in Select
  Mission), Esc at 80.5 s to skip the mission's intro. Stops every
  10 s from 10 s to 200 s, and at 45 s and 80.5 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium III, 256 MB, the built-in Windows 98 SE at 800x600. The
  ToadForce draws in software, as the run's window has no OpenGL.
  200000 cycles, from 2003-03-01 12:00:00.
- **What it reaches:** the start-up checks (the game loads
  `dpnhpast.dll` and stops with "This application requires DirectX
  version 8.1 or greater to run." where it can't), the menus, the
  mission's loading screen and intro, and the first mission's start
  through Direct3D 8.
- **Needs:** #3895's fix (DirectX 8.1's NAT helper DLLs). Without it the
  game shows the DirectX message by 20 s, the Enter at 40 s closes it and
  the game ends: the rest of the run is the DOS prompt.
- **Limits:** the player doesn't move in the mission.

## Scene: walk

    python fixtures/run.py fixtures/igi-2-covert-strike/walk.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=CUE

- **What it runs:** as `mission` to 90 s. The Up arrow goes down at
  95 s and up at 120 s, so the player walks forward for 25 s. The last
  stop is at 121 s.
- **Setup:** as `mission`.
- **What it reaches:** the first mission outdoors in motion, about 11
  flips and 200 million instructions an emulated second, 4 in 10 of them
  x87. The FPU's control word is 0E3Fh there: sums chopped to 53 bits,
  about 14 million an emulated second.

## Results

From builds of 0dbd15832 and fc37fc443 (#4790's fix), which gave the
same results. The table gives the emulated time, the instruction count,
and the XXH3-128 of the picture and of the named answers at each stop,
and the audio peak.

### mission

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000000 | 1561467261 | `b65160fac7c86b2d7e2fff5daa2d6258` | `562b6584d6aa38498c14d04d4332b8b7` | 0 |
| 20000 | 20000000000 | 3525892340 | `b51a10493295171c22c46cedc2200d9a` | `4a22df1c5e97e90cbf0f7381eb2072a2` | 0 |
| 30000 | 30000000000 | 4777061757 | `6431be12a537d5a293c58048c047f3fa` | `dc036c08049e1a2b892e61f9a0f8dc8a` | 0 |
| 40000 | 40000000000 | 6160766289 | `e2ef70aa72ffb7071933cbb98d6b9136` | `ef6a22a153a3cc50f30f57023b59e121` | 7558 |
| 45000 | 45000000985 | 6728423182 | `1bf34235b876ee2287fe173771dccbb5` | `07bb22ba4b80aeea52061f8c65a12f75` | 13720 |
| 50000 | 50000000000 | 7668377824 | `5ee97d9562ddbbc9239ca3362c8dc95c` | `eb4247c143e9586f75e627f870f77491` | 9435 |
| 60000 | 60000000000 | 9611888843 | `fd3ec75f4a6068f71359f34c081f8f61` | `76df3cb531eb88419c4b9f389ae61fee` | 0 |
| 70000 | 70000000000 | 11505744948 | `923d51f67143365634f389abeb40753e` | `d670169617e01a227fabcea6f37de7d5` | 0 |
| 80000 | 80000001480 | 12780393772 | `0d000fee9433e5346c48226742ed9c0b` | `ec573e6e29ba2d97279927b8f0c528d9` | 17732 |
| 80500 | 80500000000 | 12839025808 | `c66c7081347ab86e3947f4d7c807a374` | `4c5e80868ba13479867611da6b95887a` | 17255 |
| 90000 | 90000000000 | 14717790266 | `f6c7ec33a85a2f9668fd05032e9c363c` | `d2ca36cc0c2da0506d2daefb68c203e4` | 20931 |
| 100000 | 100000000000 | 16701214178 | `f589b560c4b8f5e6023c86aeeb2fbb16` | `dc376918c817958447240cec5b7b7e4c` | 4951 |
| 110000 | 110000000000 | 18684678704 | `d74084e254192ef58854b5c01f892665` | `bccbd7bda858fd766d9a5d14a3a546ad` | 4958 |
| 120000 | 120000000000 | 20668005286 | `2750bd702e71683b0286d761a9f21dff` | `eeebbda51016f96c85c8b2fb9b0f59be` | 8500 |
| 130000 | 130000000000 | 22651469212 | `3264689f48826614465fa17412428f74` | `6b7819a3ae187f99e9a40d0cbba21891` | 8682 |
| 140000 | 140000000000 | 24634901395 | `fff23d31f3ee290ea5a6715555573a03` | `294143a74fa83b7152fa19aab17262e1` | 5396 |
| 150000 | 150000000000 | 26618225811 | `4619e9f47b7a9737a4b77be7e7218473` | `859535b360ddd8cb2c58dbf7b8bc7ab6` | 5697 |
| 160000 | 160000000000 | 28601624857 | `82280adfeb29ea59cc52308ae22685be` | `58a3dc7bcde0f6e206b4574c4bbd7cbd` | 7539 |
| 170000 | 170000000000 | 30585020606 | `1d78a0b80b1c2f36714d2f313bb579e6` | `185f70fa3f6dd269bd18128d921b213f` | 6374 |
| 180000 | 180000000000 | 32568422843 | `4823053f20876885e87eb8e9762076a0` | `9754c57e75ad3c0e72b1b6af4eee5e75` | 7557 |
| 190000 | 190000000000 | 34551852576 | `6521201649a756fb6df53ba11768a117` | `1538b7eb8b9131f62be3d03e2c0eb18e` | 4277 |
| 200000 | 200000000000 | 36535322027 | `c3d0feac65f823e4ed7b8d09bc03993f` | `5d3aa5a689fc74fa1eb6acb146516848` | 7295 |

### walk

From a build of 30ff6bb17.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000000 | 1541548769 | `b65160fac7c86b2d7e2fff5daa2d6258` | `dbf7ebd930ea257c151e8ab49da747d5` | 0 |
| 20000 | 20000000000 | 3506242672 | `b51a10493295171c22c46cedc2200d9a` | `91ad2bacbd9bfb005906aea655deff54` | 0 |
| 30000 | 30000000000 | 4757407590 | `6431be12a537d5a293c58048c047f3fa` | `f76fc8d2c4617479926afd6172d3ac73` | 0 |
| 40000 | 40000032630 | 6151511464 | `e2ef70aa72ffb7071933cbb98d6b9136` | `4600f85b071e1b87073bd8e9dc49ec8a` | 7634 |
| 45000 | 45000000000 | 6719202116 | `1bf34235b876ee2287fe173771dccbb5` | `931d4c0193e41400d58ebabf4b2f9411` | 11307 |
| 50000 | 50000000000 | 7658479754 | `5ee97d9562ddbbc9239ca3362c8dc95c` | `7f0fad85b94ec2b41d0257f5de763e99` | 8817 |
| 60000 | 60000000000 | 9602037562 | `fd3ec75f4a6068f71359f34c081f8f61` | `b502dcc38b7c7f0565160eaff76f2578` | 0 |
| 70000 | 70000000000 | 11495862844 | `923d51f67143365634f389abeb40753e` | `4f8cab2ca96f4645f36279c9e54452eb` | 0 |
| 80000 | 80000000000 | 12771186207 | `0d000fee9433e5346c48226742ed9c0b` | `4328ad1e8c94cadfe3e853fcf9498915` | 20123 |
| 80500 | 80500000000 | 12829833228 | `c66c7081347ab86e3947f4d7c807a374` | `8e7b7b175292297e7433cf05e96155f8` | 16472 |
| 90000 | 90000000000 | 14707839922 | `f43cfa742b34d3b476ddad512a72062d` | `402403e331b0245a6439c4f1d06202cd` | 20286 |
| 95000 | 95000000000 | 15699519717 | `bb17b72798dfd2dc569ac2b6bd10c365` | `44e7318b7235e2a45c8daf784448e363` | 5361 |
| 100000 | 100000000000 | 16691275444 | `07dedaa0361cbbb025cae3972a604ef2` | `b8f1dc2137662b74c94ff4bb105dc407` | 10392 |
| 104000 | 104000000000 | 17484571882 | `94bc000300fd0b9ec3aa2c449717765a` | `72b3fc54fd7bf5ae9bfa6a6ff5ca5efc` | 7764 |
| 108000 | 108000000000 | 18277838387 | `b786c9c37a09296acfebdf5927a95fcd` | `a3daaf18be6fa20767e3e315c0e3b526` | 7192 |
| 112000 | 112000000000 | 19070756709 | `b602c7f935308c3dd63c14be3f4f6e34` | `d872939e35ce7cff5ca57f26a81644dc` | 10424 |
| 116000 | 116000000000 | 19863582209 | `eecdf215275a2574adb73d120d3fc0b0` | `d7345140f8db66c1e1fb2b5f40824a2e` | 6829 |
| 120000 | 120000000000 | 20656740263 | `49adf21ed1583e2ec874b0aecacaf891` | `54b52cb506fd4f5df773756f65e8725c` | 28060 |
| 121000 | 121000000000 | 20855065751 | `387a3b2c0d0f8c8702ad4bce3bbc3f5d` | `f619dcc8d0ea65fd0fafabd82389607c` | 32768 |
