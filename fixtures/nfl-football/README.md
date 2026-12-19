# NFL Football for Windows

## Release and setup

The scene starts NFL Football for Windows (Konami, 1995), installed
from its two floppies with its own setup under the built-in Windows
98 SE, to `C:\NFL`. The game's version is unknown. No patch was found
or installed.

- `--arg installed=DIR` is the folder that setup installed to C:, with
  `NFL\NFL.EXE` and its DLLs in it. It is C: in the machine, with an
  overlay, so a run changes nothing in it. The game needs no disc.

`files.json` has the XXH3-128 of the program and of the three DLLs in
its folder.

## Scene: title

    python fixtures/run.py fixtures/nfl-football/title.plan.json \
        --setup depth8 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `NFL.EXE`, from `[autoexec]`, with no input. The
  stops are at 5, 10, 15, 20, 30, 45 and 60 s.
- **Setup:** `depth8.conf` and `depth16.conf`, the built-in Windows
  98 SE with `win32_depth=8` or `16`, a Voodoo3 drawn in software
  (checked at every stop), `pentium_ii`, the default memory. 100000
  cycles, from 1995-11-01 12:00:00. The named answers are the
  instruction count, `idle_skip.skipped`, the picture's width, height
  and depth, and the presents; each stop also saves the sound's peak.
- **What it reaches:** the game's start, where it calls
  `GetInputState` in a loop and peeks for keys and mouse buttons only
  (#3931). While `GetInputState` reports the queued mouse move, the loop
  never ends and the window stays black. Once it ends, the Konami logo
  and the animated title follow.
- **Why the stops are at fixed times:** the scene's purpose is to show
  the stall, so a wait for the logo would never be met on a build that
  stalls, and the run would end as incomplete. Both kinds of build play
  the same stops.
- **Limits:** the plan gives no input after the title. Nothing past the
  title is reached.

### Results

Builds: main at c089430ea, and pull request #4013 at 51c729591.
`cargo -v`'s output for each build shows that cargo compiled rust-dos
from a checkout of that commit, with no `Fresh` line, and that it
compiled `src/lib.rs` and `src/main.rs`.

On main the window stays black at every stop, at both depths, and the
log shows `GetInputState` returning 1 and the peeks for keys and
buttons about 2.9 million times a second each. `idle_skip.skipped`
stays at 0. The title's music, which the game opens before the loop,
plays on. On 51c729591 the Konami logo has gone and the animated title
is up by 5 s, at both depths. The game then closes its title music
("close f" through `mciSendString`), so the peaks are 0 from 15 s.
`idle_skip.skipped` is 139792840 (8 bits) and 139715356 (16 bits) by
5 s and stays there. At 16 bits the helmets are drawn on magenta
boxes.

depth8, main c089430ea:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 499713534 | `aac35de53c8abc0010643ba451974aca` | `0bed4541139788c94a0a6f378bc10433` | 2766 |
| 10000 | 10000000000 | 999706709 | `aac35de53c8abc0010643ba451974aca` | `4497efec9fb0c9f89e1cd4ba667c8142` | 5058 |
| 15000 | 15000000000 | 1499699884 | `aac35de53c8abc0010643ba451974aca` | `bb9a6100e411e915e7a9a0d856f8834e` | 5256 |
| 20000 | 20000000000 | 1999693059 | `aac35de53c8abc0010643ba451974aca` | `180f5c0173f4105cf780e1c0a923c62a` | 4854 |
| 30000 | 30000000000 | 2999679409 | `aac35de53c8abc0010643ba451974aca` | `3737c03856b5a819ce67ac99450d6354` | 4862 |
| 45000 | 45000000000 | 4499658934 | `aac35de53c8abc0010643ba451974aca` | `fbd88c333ce600c88c62482c56480371` | 3358 |
| 60000 | 60000000000 | 5999638459 | `aac35de53c8abc0010643ba451974aca` | `14cfca8020a3c469f93c71e8395f9cc3` | 0 |

depth8, 51c729591:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 482011320 | `8fc288e1132d41e8593b03450d094424` | `677413f2db7e3fd5242360d409641823` | 2780 |
| 10000 | 10000000000 | 971822981 | `938263f0ba638734860a4cb97d571f70` | `0ee22dbba7824d54d312e7344de755fb` | 1 |
| 15000 | 15000000000 | 1461634642 | `8fc288e1132d41e8593b03450d094424` | `4d68d0bbe1ded87d7d50135e3893321c` | 0 |
| 20000 | 20000000000 | 1951446303 | `8fc288e1132d41e8593b03450d094424` | `595cb457e9e4841636d743909563385e` | 0 |
| 30000 | 30000000000 | 2931069625 | `8fc288e1132d41e8593b03450d094424` | `10b9695df3be2f50a5fd64286678f65e` | 0 |
| 45000 | 45000000000 | 4400504608 | `8fc288e1132d41e8593b03450d094424` | `ff8ad86438a657eaa826a7015da1d2e8` | 0 |
| 60000 | 60000000000 | 5869939591 | `8fc288e1132d41e8593b03450d094424` | `e233dc02157db1068804c0e48d0ffff2` | 0 |

depth16, main c089430ea:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 499711690 | `4017a1a8c398d6f5dffb383fb487295a` | `7b7622028629e8b48116be282344afd5` | 2762 |
| 10000 | 10000000000 | 999704865 | `4017a1a8c398d6f5dffb383fb487295a` | `40aff81a0f7cf08884900a3c58774285` | 5060 |
| 15000 | 15000000000 | 1499698040 | `4017a1a8c398d6f5dffb383fb487295a` | `b0cc2dfd9d8f5ee9d7a838e5883a7559` | 5247 |
| 20000 | 20000000000 | 1999691215 | `4017a1a8c398d6f5dffb383fb487295a` | `c2f032076e1920b41066c55fe8b4ed1c` | 4858 |
| 30000 | 30000000000 | 2999677565 | `4017a1a8c398d6f5dffb383fb487295a` | `30af07678ac0f970645e57803f7fa588` | 4854 |
| 45000 | 45000000000 | 4499657090 | `4017a1a8c398d6f5dffb383fb487295a` | `21bb1acfc6541b59b442109694ab40eb` | 3360 |
| 60000 | 60000000000 | 5999636615 | `4017a1a8c398d6f5dffb383fb487295a` | `1a8e84ccb64d60d628282e0855618e5f` | 0 |

depth16, 51c729591:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000000 | 465232516 | `c3f2ac68ebc9704421ad02040a626aa1` | `ceab31e610f544a12c5bfa26b47140b9` | 2784 |
| 10000 | 10000000000 | 945398235 | `c3f2ac68ebc9704421ad02040a626aa1` | `982b7292e8d570e1d9dd75a0972f9c94` | 1 |
| 15000 | 15000000000 | 1425563954 | `c3f2ac68ebc9704421ad02040a626aa1` | `b21c95ac9d9cac58edc0cfde6bc66e96` | 0 |
| 20000 | 20000000000 | 1905729673 | `c3f2ac68ebc9704421ad02040a626aa1` | `53bdfe4ac6bdd2d709e1bba746cb8e9b` | 0 |
| 30000 | 30000000000 | 2866061111 | `c3f2ac68ebc9704421ad02040a626aa1` | `68e01f39139b5cce6441fe386f958452` | 0 |
| 45000 | 45000000000 | 4306351732 | `3ace926acff112933db2107ef8983a51` | `137a23a8d4d562750d3cee67e9537f57` | 0 |
| 60000 | 60000000000 | 5746848889 | `3ace926acff112933db2107ef8983a51` | `d1f58b879a01de6726f76e3e650767c7` | 0 |

## Scene: title on a 486

    python fixtures/run.py fixtures/nfl-football/title-486.plan.json \
        --setup trio486 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** the title scene's `NFL.EXE` with no input, on
  the machine the game's uploads are charged for: `cpu=486`, an S3
  Trio (`svga_s3`, checked at every stop), the built-in Windows 98 SE
  at 8 bits. 20000 cycles, from 1995-11-01 12:00:00. The stops are at
  4 to 10 s each second, then 12, 15, 20 and 30 s, while the helmet
  animation runs. The named answers and audio peaks are the title
  scene's.
- **What it shows:** the animation's frames as they come at the
  charged speed of its SetDIBits calls. At 20000 the speed is above
  the 486's rate (13,569 instructions a ms), so the charges are those
  instructions' time.
- **Limits:** no input; nothing past the title.

### Results

Builds: the branch at 0b1a928d3 and at a7d56de1f, whose cargo `-v`
output shows rust-dos compiled from a checkout of that commit. The two
runs are identical at every stop (`compare.py`: pictures, named
answers, audio peaks), as the rule for uploads below the period rate
doesn't reach a speed above it. a7d56de1f:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000000 | 65701901 | `585dd34502b5d51547bb42d4bd3ac50d` | `50ae78563ade6eea6c36e5695d2b6b05` | 2790 |
| 5000 | 5000000000 | 82426221 | `db16176aaaeae36d8cbe6baf2f7bafcb` | `eeab820de89ae01f1f1a40c8bffdbb58` | 117 |
| 6000 | 6000000000 | 99149750 | `ede23cf4c565b024795a0bc3b20da665` | `3323ae27ab1edf1127a4d28e6c0f28a2` | 21 |
| 7000 | 7000000000 | 115875376 | `db16176aaaeae36d8cbe6baf2f7bafcb` | `759014a91ff9b642c11c53060bec68ca` | 2 |
| 8000 | 8000000000 | 132598905 | `585dd34502b5d51547bb42d4bd3ac50d` | `e08fc5a2102a87d2f5f7662088d556d5` | 0 |
| 9000 | 9000000000 | 149323240 | `db16176aaaeae36d8cbe6baf2f7bafcb` | `079626543ff5d781b733e8647b4de348` | 0 |
| 10000 | 10000000000 | 166046754 | `ede23cf4c565b024795a0bc3b20da665` | `f2646124e78d304d71929ce40f2c7c31` | 0 |
| 12000 | 12000000000 | 199495909 | `585dd34502b5d51547bb42d4bd3ac50d` | `8aca9321088c677d61f0349ba9181d7b` | 0 |
| 15000 | 15004552600 | 249781214 | `cc14675032ffc2260d25f5b11360e5a9` | `71c9c5231a7ee56cdf224d3b6d0c8ddb` | 0 |
| 20000 | 20000000000 | 333496778 | `db16176aaaeae36d8cbe6baf2f7bafcb` | `e19fb63b48d406f9e87adbfed98786a3` | 0 |
| 30000 | 30000000000 | 500738650 | `db16176aaaeae36d8cbe6baf2f7bafcb` | `93275eab09fdcd9faf97ca84fcd01df2` | 0 |

### With the game fix for the play clock

The game fix `nfl-football-win31-ticks` (#4685) gives `NFL.EXE`
Windows 3.1's 54.925 ms GetTickCount. The title's choice of helmets
and of the clip in the middle depends on the tick count, so from about
1.5 s the title shows other helmets and another clip than the tables
above, and every picture's hash differs. The helmet
animations' timing doesn't move: sampled every 25 ms on `trio486`, the
first runs from about 1505 to 1607 ms with and without the fix, the
second from 2034 to 2076 ms without it and from 2050 to 2127 ms with
it, within a tick or two. Build: #4685 at 3f7dadb32, whose cargo `-v`
output shows rust-dos compiled from a checkout of that commit. Run on
`trio486` with `game_fixes_off=nfl-football-win31-ticks` in the
setup's `[emulator]`, the same build gives the a7d56de1f table above,
at every stop.

title, depth8, 3f7dadb32:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000698570 | 475763829 | `0ed859977ad4f819ff513743381b54e7` | `47e9c5b1ae7a96f3bbe2d3e2d52684c4` | 2785 |
| 10000 | 10000000000 | 960315674 | `c4541d0d95b57d0243b4839d8f1d2155` | `a9ce718e2582fa54728b4f8725feab93` | 1 |
| 15000 | 15000000000 | 1444938030 | `0ed859977ad4f819ff513743381b54e7` | `3a2455c4de974cb3803067afed9c5a78` | 0 |
| 20000 | 20000000000 | 1929560344 | `2d823ed0623ba6ff3793a4eea7a38d04` | `5714706081b2fd3a320f294fd21d8600` | 0 |
| 30000 | 30000000000 | 2898805169 | `2d823ed0623ba6ff3793a4eea7a38d04` | `7970eff58fdb12fe7214cfc3ee30ba1b` | 0 |
| 45000 | 45000000000 | 4352671583 | `0ed859977ad4f819ff513743381b54e7` | `f4f62462cd51aff60453e06f9a36a1ac` | 0 |
| 60000 | 60000000000 | 5806538722 | `2d823ed0623ba6ff3793a4eea7a38d04` | `21aca96dd9b14b4304d39a52a5911b6c` | 0 |

title-486, trio486, 3f7dadb32:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000000 | 67796079 | `224c6647a8e4d0a01486cd9409397d0b` | `b8d23d8f87dafe6a9f6bac60f84b2d7a` | 2790 |
| 5000 | 5004062850 | 85591781 | `224c6647a8e4d0a01486cd9409397d0b` | `0c7f932670ed9c3d526d2ea53f72233b` | 71 |
| 6000 | 6000000000 | 103304663 | `6082813f92cdb59ee12f41168fb7abdd` | `0afe145601bd503944555d81e747d045` | 7 |
| 7000 | 7000000000 | 121119580 | `6082813f92cdb59ee12f41168fb7abdd` | `9c3d3254ebfa44cf0806e7ef8cac36ca` | 0 |
| 8000 | 8000000000 | 138934497 | `6082813f92cdb59ee12f41168fb7abdd` | `cb4b8cf9648510dac38b47604d1ab28c` | 0 |
| 9000 | 9000000000 | 156749414 | `6082813f92cdb59ee12f41168fb7abdd` | `7121b9bcc47e08f5a05aee3cea29bf78` | 0 |
| 10000 | 10002033800 | 174505046 | `6082813f92cdb59ee12f41168fb7abdd` | `7184580dbdf4e96520af35ddc30582f4` | 0 |
| 12000 | 12000000000 | 210073426 | `0af242135b775fc51b47b6c17294d2bc` | `7fbb17ff052614e2038e5fefdc73c098` | 0 |
| 15000 | 15000060700 | 263418919 | `0af242135b775fc51b47b6c17294d2bc` | `12d436413a223417b49f747829495d29` | 0 |
| 20000 | 20000000000 | 352350369 | `224c6647a8e4d0a01486cd9409397d0b` | `083f03f6a6b9d37e63a9eaf5c6d447cc` | 0 |
| 30000 | 30000000000 | 530255560 | `224c6647a8e4d0a01486cd9409397d0b` | `469bf964c8dcf3c311627d37acdc1fd8` | 0 |

## Scene: practice snap

    python fixtures/run.py fixtures/nfl-football/practice-snap.plan.json \
        --setup depth8 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** the title scene's `NFL.EXE` and `depth8` setup
  (100000 cycles), then the mouse: File, New, OK, OK for Denver, Game,
  Practice Field, an offensive and a defensive play, and a click on
  the field to snap the ball. A shot each second follows the play.
  At 48 s it clicks Continue in the commentary, picks the next two
  plays and snaps again.
- **What it shows:** #4016. The game's play clock gains each frame's
  GetTickCount milliseconds divided by 10, the remainder dropped. With
  1 ms ticks and frames under 10 ms, the clock stands still, and the
  ball is never snapped: the players stay on the line. With Windows
  3.1's 54.925 ms ticks (the game fix `nfl-football-win31-ticks`),
  each frame adds 5, and the play runs.
- **Setup:** `depth8.conf`. To see the bug, add
  `game_fixes_off=nfl-football-win31-ticks` under `[emulator]`.
- **Limits:** the clicks go at fixed times, not after waits, so that a
  build that stalls plays the same stops. A build much slower than
  these may click before a dialog is up.

### Results

Build: #4685 at 3f7dadb32, whose cargo `-v` output shows rust-dos
compiled from a checkout of that commit. With the fix, the ball is
snapped at 38 s, the play runs until the commentary at 45 s (`play45`
to `commentary` show the same picture), and the second play runs from
56 s. With `game_fixes_off=nfl-football-win31-ticks`, `presnap` is the
same picture as with the fix. After the click the view moves to the
ball, and from 39 s to 48 s every shot is one picture: both teams
stand in formation on the line. No commentary comes, so the later
clicks land on the field, and to the end of the run the players stay
on the line.

With the fix:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1929560344 | `2d823ed0623ba6ff3793a4eea7a38d04` | `5714706081b2fd3a320f294fd21d8600` | 2785 |
| 21000 | 21000000010 | 1935394777 | `5114c54d58e6c6c1f30fbfeaa91f4a21` | `5e3415e0659009a1bb2a5307642a1150` | 0 |
| 23000 | 23000000010 | 1935419101 | `4e9dc63f3ff1db970791dc2eed3dd768` | `eb53838805002d62381fa2237a14cecd` | 0 |
| 25000 | 25000000010 | 1935466102 | `a091d0578c2b20d90cc3a38f406a3886` | `4f9efcddc668fdf92c682540d09123ed` | 0 |
| 28000 | 28000000000 | 2211633925 | `3cbc62fec7f8df9546a1301063204d52` | `dc30765aca730b471484a3d73d64f28a` | 0 |
| 29000 | 29000000010 | 2217440349 | `47251dc56723e5bce4c144dc5a730855` | `9cda3287ca06c3694e7e8913de06aafe` | 0 |
| 33000 | 33000000010 | 2253675247 | `d54cdb8753c269c0f8d9a12dfcc92a1e` | `7020ee4c463c2630d6f0ba800a3d12ad` | 0 |
| 35000 | 35000000010 | 2254308996 | `8a85b2516e18d5224731dc6e273c7757` | `9e9d7946b9ba5d6e79ab6cbb932b1e4f` | 0 |
| 38000 | 38000483590 | 2275328854 | `97eea86f07a74e540c02ac7cfccae62c` | `9f0ff8a790c9df35b03a7cc5baaf3e77` | 32512 |
| 39000 | 39000012140 | 2282868276 | `5b8df672bcbb7029627317b64e1c8493` | `94524393ab585181347cbd23176074d2` | 32768 |
| 40000 | 40001012650 | 2289591793 | `0b9d812e1366ffdb53cfce1648540b42` | `15f861d1e43df30344539ea46d62dc6a` | 32768 |
| 41000 | 41000000450 | 2296128611 | `b932c7a5d6e4fac2fd477990e528b0b2` | `e34c68af0a19561fb6a9642173c4fbed` | 32768 |
| 42000 | 42003086840 | 2302872084 | `849b1b864efc4078791b3093b31a8799` | `60817601714913b71e4da05f22e74f45` | 32768 |
| 43000 | 43000738450 | 2309690575 | `b14373452b0fde7b87e1275e749dd92b` | `ca8e92e48d259112ecdc67f6834c5309` | 32768 |
| 44000 | 44000000000 | 2316045909 | `019876297f6df03014d5c9452f2296e9` | `7d9f120fdc01e788e165f0210ee6e220` | 23808 |
| 45000 | 45000000010 | 2321933436 | `f3002eff50a1ed21b4e72e2c2f7a7ac1` | `872b83b9bb024d23e47c366d0217dda9` | 0 |
| 46000 | 46000000010 | 2321935742 | `f3002eff50a1ed21b4e72e2c2f7a7ac1` | `6f334d5634b332b92b79ae92ebd9f8ca` | 0 |
| 48000 | 48000000010 | 2321940354 | `f3002eff50a1ed21b4e72e2c2f7a7ac1` | `feef015290cce09088c964ab909058a5` | 0 |
| 51000 | 51000000010 | 2326242034 | `c7823afffa116058b375ff863186a5f0` | `2e1c28858a8cfe8fff4111382137f5e6` | 0 |
| 53000 | 53000000010 | 2326875772 | `8a85b2516e18d5224731dc6e273c7757` | `f6fc35e35abc47e03b080133e394cde4` | 0 |
| 56000 | 56001943950 | 2348024923 | `97eea86f07a74e540c02ac7cfccae62c` | `69de41f0f4f8b748243a60ac2f6cad7a` | 32512 |
| 57000 | 57000000000 | 2355474226 | `5bccc7722044c630094faf30cb62d392` | `7b32f79d95765611e5c6706f9fd2bad5` | 32512 |
| 58000 | 58000011800 | 2362382433 | `cac578c593aa5f4781e875ec511f547b` | `556e2f927e4c659fb4bfb8de01cdb41d` | 32768 |
| 59000 | 59001497830 | 2368850694 | `6d77a87ceb2e29bae3b84b68b1096538` | `8f1321df9b4e97110d082756bb6b9966` | 32768 |
| 60000 | 60001078320 | 2375382221 | `02f397a2db05fb0b58068ee288d4a648` | `84eb36bba96c594b3d9e8173e56a48f3` | 0 |
| 61000 | 61000000000 | 2382135440 | `b4de6c47fbc6353ba5d0bce48b53d9f9` | `a85c788a9194612240f7e46f98b34720` | 32768 |
| 62000 | 62000453050 | 2389027054 | `c46cf3e31c6b556d5f3650922eef81d9` | `dad608f3f3bd02e9733ce4bf14096859` | 19200 |
| 64000 | 64000000010 | 2391164907 | `1140efac105c9e937bf36303a7ee35bb` | `2130747084510c6df3f01034c1e5e4d5` | 0 |

With `game_fixes_off=nfl-football-win31-ticks`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1925305327 | `cf4971225481ce837f20a7635f323e96` | `8204853c903ad867e3561696cc24a401` | 2669 |
| 21000 | 21000000010 | 1930970707 | `a747d8bfb55b6508b088ab26c539da79` | `202629d189f23bbd99649ef9019fb04d` | 0 |
| 23000 | 23000000010 | 1930995031 | `db783d3613cb6aaf902a8c65a98114ce` | `784f463313b98829addd5904c19986ae` | 0 |
| 25000 | 25000000010 | 1931042032 | `6dfd2495bc0808dd6ed1fc0aee570974` | `feadd55962c25f241410544ae0451336` | 0 |
| 28000 | 28000000000 | 2206425447 | `3cbc62fec7f8df9546a1301063204d52` | `3bcfce793324ad4aa079eb0dcd994185` | 0 |
| 29000 | 29000000010 | 2212231539 | `6dc5878e18b0c0df7cdca695267f97b1` | `25ddef472b6880285e50b12242007200` | 0 |
| 33000 | 33000000010 | 2248474096 | `d54cdb8753c269c0f8d9a12dfcc92a1e` | `7016e5d8a8d452cf6bde78a08a57c714` | 0 |
| 35000 | 35000000010 | 2249107845 | `8a85b2516e18d5224731dc6e273c7757` | `d4a33a83d667fc24691d83aab07a2e91` | 0 |
| 38000 | 38002620770 | 2267883062 | `97eea86f07a74e540c02ac7cfccae62c` | `5ba39051ce6dd924f93fb217b1b23a8e` | 32512 |
| 39000 | 39001491750 | 2273251810 | `5f425e5c608bce8b44c1263b7bf17ff7` | `0a150f215ca7a0cd0abfeb7b6bb561ee` | 32512 |
| 40000 | 40000357720 | 2278620132 | `5f425e5c608bce8b44c1263b7bf17ff7` | `4bdde5fd3c81b095d3bbe7a77070d29b` | 32512 |
| 41000 | 41000002920 | 2284008289 | `5f425e5c608bce8b44c1263b7bf17ff7` | `1136b85500cadf989d6bd1a4f2c94e50` | 32512 |
| 42000 | 42003266310 | 2289384716 | `5f425e5c608bce8b44c1263b7bf17ff7` | `a3142d05b3cb261afc3fb2e4b4845d7e` | 32256 |
| 43000 | 43002128000 | 2294752610 | `5f425e5c608bce8b44c1263b7bf17ff7` | `078c513e2ee516fc3df5a90ec6335dfc` | 32512 |
| 44000 | 44000990710 | 2300120531 | `5f425e5c608bce8b44c1263b7bf17ff7` | `1c3771da382e8f0a64d522bb598a3e0e` | 32512 |
| 45000 | 45000332010 | 2305490260 | `5f425e5c608bce8b44c1263b7bf17ff7` | `1fbb3d604b69c37fc09fa780618481a0` | 32512 |
| 46000 | 46000001200 | 2310882214 | `5f425e5c608bce8b44c1263b7bf17ff7` | `fb44dab1a86cddd8b3fd49a0fce49cb8` | 32512 |
| 48000 | 48001623980 | 2321621033 | `5f425e5c608bce8b44c1263b7bf17ff7` | `5c01ab7dcff87af54ad418b74873eca8` | 32512 |
| 51000 | 51003401430 | 2337754153 | `839155ab28f541eec7638e57b7ef585f` | `744b95db3191278319f8c2366c2f762a` | 32512 |
| 53000 | 53001135670 | 2348491027 | `97eea86f07a74e540c02ac7cfccae62c` | `760f686bfa34cfc448be4969f57eda30` | 32512 |
| 56000 | 56002913670 | 2364624202 | `97eea86f07a74e540c02ac7cfccae62c` | `05dd6a6b59e6fdd6a96516b2ed247dc0` | 32512 |
| 57000 | 57001792170 | 2369993777 | `5f425e5c608bce8b44c1263b7bf17ff7` | `1bd1d78d9eb55768e1520636a839ff7e` | 32512 |
| 58000 | 58000653980 | 2375361683 | `5f425e5c608bce8b44c1263b7bf17ff7` | `f388213b2e664121ab49acc0d59317db` | 32512 |
| 59000 | 59000000000 | 2380731809 | `5f425e5c608bce8b44c1263b7bf17ff7` | `151ad271c5e8ad005702c417b1b14b28` | 32512 |
| 60000 | 60003555170 | 2386125452 | `5f425e5c608bce8b44c1263b7bf17ff7` | `3eb7220bfb8c419374a79651294d760e` | 32512 |
| 61000 | 61002423500 | 2391494010 | `5f425e5c608bce8b44c1263b7bf17ff7` | `d0dfb366d10cdc73878f2ad58194abb6` | 32512 |
| 62000 | 62001282070 | 2396861592 | `5f425e5c608bce8b44c1263b7bf17ff7` | `3184cdb36db6be35adac48b13d5e1b63` | 32512 |
| 64000 | 64000011180 | 2407619735 | `5f425e5c608bce8b44c1263b7bf17ff7` | `5860e0da9d2c239fbd706685dddc1361` | 32512 |
