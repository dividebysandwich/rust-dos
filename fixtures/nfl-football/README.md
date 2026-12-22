# NFL Football for Windows

## Release and setup

The scene starts NFL Football for Windows (Konami), installed from its
two floppies with its own setup under the built-in Windows 98 SE, to
`C:\NFL`. Its `NFL.EXE` is 295,040 bytes, the size the game fix
`nfl-football-win31-ticks` matches. No patch or later version was found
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
  98 SE with `windows_color_depth=8` or `16`, a Voodoo3 drawn in software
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

The game fix `nfl-football-win31-ticks` (#4685) gives `NFL.EXE` Windows
3.1's 54.925 ms GetTickCount. The title's choice of helmets and of the
clip in the middle depends on the tick count, so from about 1.5 s the
title shows other helmets and another clip than the tables above, and
every picture's hash differs. The helmet animations' timing doesn't
move: sampled every 25 ms on `trio486`, the first runs from about 1505
to 1607 ms with and without the fix, the second from 2034 to 2076 ms
without it and from 2050 to 2127 ms with it, within a tick or two.
Build: #4685 at 3f7dadb32, whose cargo `-v` output shows rust-dos
compiled from a checkout of that commit. Run on `trio486` with
`game_fixes_off=nfl-football-win31-ticks` in the setup's `[emulator]`,
the same build gives the a7d56de1f table above, at every stop.

The setups list the fixes they take, `game_fixes=nfl-football-win31-ticks`
in `[emulator]`, so a later fix for the game leaves their results as they
are until it is added to the list (#4691).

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
  (100000 cycles), then the mouse: File, New, OK and OK for Denver at
  fixed times on the title, then Game and Practice Field once the
  training camp is up, an offensive and a defensive play once each
  dialog is up, and a click on the field to snap the ball once the
  teams are on the line. Ten shots, a second apart, follow the snap.
- **What it shows:** #4016. The game's play clock gains each frame's
  GetTickCount milliseconds divided by 10, the remainder dropped. With
  1 ms ticks and frames under 10 ms, the clock stands still, and the
  ball is never snapped: the players stay on the line. With Windows
  3.1's 54.925 ms ticks (the game fix `nfl-football-win31-ticks`),
  each frame adds 5, and the play runs.
- **Setup:** `depth8.conf`. To see the bug on a build with the fix, add
  `game_fixes_off=nfl-football-win31-ticks` under `[emulator]`.
- **Waits:** `camp` (the training camp's screen), `offense` and
  `defense` (the play dialogs) and `presnap` (the teams on the line)
  are pictures that stay until the next click, and are the same with
  and without the fix. The shots after the snap count from `presnap`,
  so a build that stalls plays the same stops. The clicks on the title
  are at fixed times: the title takes them whenever it is up.
- **Limits:** one play. The commentary after it waits for a click,
  which a build that stalls never gets to.

### Results

Builds: #4685 at 3f7dadb32, whose cargo `-v` output shows rust-dos
compiled from a checkout of that commit, with the fix and with
`game_fixes_off=nfl-football-win31-ticks`, and a release build of main
at fa02a7e75. Every wait is met in all three runs, within 2 ms of the
same emulated time.

With the fix the ball is snapped, the play runs in `play01` to
`play05`, and from `play06` the commentary is up. Without it, on both
builds, `presnap` is the same picture as with the fix, and from
`play01` to `play10` every shot is one picture: the view has moved to
the ball and both teams stand in formation on the line. The two runs
without the fix give the same pictures at every stop; the title's
helmets differ from the run with it, as in the title scenes.

3f7dadb32, with the fix:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1929560344 | `2d823ed0623ba6ff3793a4eea7a38d04` | `5714706081b2fd3a320f294fd21d8600` | 2785 |
| 21000 | 21000000010 | 1935394777 | `5114c54d58e6c6c1f30fbfeaa91f4a21` | `5e3415e0659009a1bb2a5307642a1150` | 0 |
| 23000 | 23000000010 | 1935419101 | `4e9dc63f3ff1db970791dc2eed3dd768` | `eb53838805002d62381fa2237a14cecd` | 0 |
| 25000 | 25000000010 | 1935466102 | `a091d0578c2b20d90cc3a38f406a3886` | `4f9efcddc668fdf92c682540d09123ed` | 0 |
| camp+500 | 26050000000 | 2023510631 | `ceb54bffeece1b976f374cd7f03ee96b` | `daacff72e0adafcdfb02dd31598c1d3f` | 0 |
| camp+1500 | 27050000010 | 2029317811 | `250928d44105beff50d69d380cce1f35` | `1df5b1ef424a34e9b585434a597cac18` | 0 |
| offense+500 | 28330000010 | 2065493447 | `d54cdb8753c269c0f8d9a12dfcc92a1e` | `bdddb4390e94b07890784704db0a0b19` | 0 |
| defense+500 | 28950000010 | 2066123079 | `8a85b2516e18d5224731dc6e273c7757` | `ef93ef920ded6321d5b80cc2a72c51f2` | 0 |
| presnap+500 | 29752078770 | 2073477832 | `97eea86f07a74e540c02ac7cfccae62c` | `557eebead6b2fb7fb8c78510fdf2bfff` | 32512 |
| presnap+1500 | 30750617770 | 2080735694 | `6c1d137961bf3a430182852d3004d005` | `77cc053e3da47a4a387d12046e3cd6a7` | 32512 |
| presnap+2500 | 31752812230 | 2087506799 | `be464c26c00e3d4a28601decb6543c93` | `a4723cd5a94db8bca909b02bdb54881c` | 32768 |
| presnap+3500 | 32752157920 | 2094064300 | `f33dbf10d1333ca241ff5776a86e85fe` | `98ebe0cfdfddda708e6809d081a280a7` | 32768 |
| presnap+4500 | 33752697790 | 2100581501 | `735e811c768ac1eccfdcabd215eebee3` | `17c33ec4aadc931d12e1d9b2f78bdb5c` | 32768 |
| presnap+5500 | 34751220760 | 2106879340 | `1227b398da3a8ceae651f125052c44b4` | `6c960970cf875c418b399cfdfc1400f2` | 23808 |
| presnap+6500 | 35750000010 | 2109954919 | `c6f8b6e15ff289d7b94592e4d60f52d7` | `b9fd666e4fe9a2e3486d702645a60b6d` | 0 |
| presnap+7500 | 36750000010 | 2109957242 | `c6f8b6e15ff289d7b94592e4d60f52d7` | `9d6e5f2417906598cdc19915961cd5b5` | 0 |
| presnap+8500 | 37750000010 | 2109959548 | `c6f8b6e15ff289d7b94592e4d60f52d7` | `c9a0864eff8359f5ee1376329fa6b607` | 0 |
| presnap+9500 | 38750000010 | 2109961854 | `c6f8b6e15ff289d7b94592e4d60f52d7` | `f93a694f2aad92fb5d53e20dff8f4425` | 0 |
| presnap+10500 | 39750000010 | 2109964160 | `c6f8b6e15ff289d7b94592e4d60f52d7` | `452e219c8d5be9c02341e4b271ae8019` | 0 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| camp | wait_frame | 25550000000 | 1975276753 | 439 |
| offense | wait_frame | 27830000010 | 2065492294 | 670 |
| defense | wait_frame | 28450000010 | 2066121909 | 10 |
| presnap | wait_frame | 29250727810 | 2070357011 | 190 |

3f7dadb32, with `game_fixes_off=nfl-football-win31-ticks`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1925305327 | `cf4971225481ce837f20a7635f323e96` | `8204853c903ad867e3561696cc24a401` | 2669 |
| 21000 | 21000000010 | 1930970707 | `a747d8bfb55b6508b088ab26c539da79` | `202629d189f23bbd99649ef9019fb04d` | 0 |
| 23000 | 23000000010 | 1930995031 | `db783d3613cb6aaf902a8c65a98114ce` | `784f463313b98829addd5904c19986ae` | 0 |
| 25000 | 25000000010 | 1931042032 | `6dfd2495bc0808dd6ed1fc0aee570974` | `feadd55962c25f241410544ae0451336` | 0 |
| camp+500 | 26050000000 | 2019086561 | `ceb54bffeece1b976f374cd7f03ee96b` | `13de37e28e9e47492ce95924a02d06c7` | 0 |
| camp+1500 | 27050000010 | 2024697556 | `ecd7896248bfa4f28be30d32da3e27c7` | `aa55fd82961c972e92294ada7c2d190c` | 0 |
| offense+500 | 28330000010 | 2060931029 | `d54cdb8753c269c0f8d9a12dfcc92a1e` | `aacd360c215aa2b75e7357a9f5e3adc6` | 0 |
| defense+500 | 28950000010 | 2061560661 | `8a85b2516e18d5224731dc6e273c7757` | `3f3bc053a1b9d0ca5d64b4b74d98f5da` | 0 |
| presnap+500 | 29753051940 | 2068515120 | `97eea86f07a74e540c02ac7cfccae62c` | `9eca2a40b567661d45185df772455250` | 32512 |
| presnap+1500 | 30751926220 | 2073884273 | `5f425e5c608bce8b44c1263b7bf17ff7` | `9cacc7b473a989ff016e66f9157d824b` | 32512 |
| presnap+2500 | 31751265680 | 2079253743 | `5f425e5c608bce8b44c1263b7bf17ff7` | `4b044883351a6fb90851dc2dc6e8211a` | 32512 |
| presnap+3500 | 32751012570 | 2084646703 | `5f425e5c608bce8b44c1263b7bf17ff7` | `5c64a4559c9d416e1ab48840f96b981b` | 32512 |
| presnap+4500 | 33753691940 | 2090016220 | `5f425e5c608bce8b44c1263b7bf17ff7` | `e241698ace9c313c03d7f1baea2adc6e` | 32512 |
| presnap+5500 | 34752557730 | 2095384524 | `5f425e5c608bce8b44c1263b7bf17ff7` | `7ed858f14e6f3bca3fd83b5787756ef5` | 32512 |
| presnap+6500 | 35751425320 | 2100753008 | `5f425e5c608bce8b44c1263b7bf17ff7` | `268b127a598a20761e625cba6dffd000` | 32256 |
| presnap+7500 | 36751008470 | 2106139783 | `5f425e5c608bce8b44c1263b7bf17ff7` | `7e2ffe4cda2b9bb964045e4107456b0e` | 32512 |
| presnap+8500 | 37754321150 | 2111516241 | `5f425e5c608bce8b44c1263b7bf17ff7` | `bb54d2266e6fe7735a1122db2861de9e` | 32512 |
| presnap+9500 | 38753189500 | 2116884801 | `5f425e5c608bce8b44c1263b7bf17ff7` | `762e751d7d07008c69cd6a215e7b8fc8` | 32512 |
| presnap+10500 | 39752051430 | 2122252719 | `5f425e5c608bce8b44c1263b7bf17ff7` | `963f1dfe558e1e322a20aab8a54b2953` | 32512 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| camp | wait_frame | 25550000000 | 1970852683 | 439 |
| offense | wait_frame | 27830000010 | 2060929876 | 670 |
| defense | wait_frame | 28450000010 | 2061559491 | 10 |
| presnap | wait_frame | 29251016880 | 2065815614 | 191 |

Main at fa02a7e75:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1925305327 | `cf4971225481ce837f20a7635f323e96` | `8204853c903ad867e3561696cc24a401` | 2669 |
| 21000 | 21000000010 | 1930970707 | `a747d8bfb55b6508b088ab26c539da79` | `202629d189f23bbd99649ef9019fb04d` | 0 |
| 23000 | 23000000010 | 1930995031 | `db783d3613cb6aaf902a8c65a98114ce` | `784f463313b98829addd5904c19986ae` | 0 |
| 25000 | 25000000010 | 1931042032 | `6dfd2495bc0808dd6ed1fc0aee570974` | `feadd55962c25f241410544ae0451336` | 0 |
| camp+500 | 26050000000 | 2019086561 | `ceb54bffeece1b976f374cd7f03ee96b` | `13de37e28e9e47492ce95924a02d06c7` | 0 |
| camp+1500 | 27050000010 | 2024697556 | `ecd7896248bfa4f28be30d32da3e27c7` | `aa55fd82961c972e92294ada7c2d190c` | 0 |
| offense+500 | 28330000010 | 2060931029 | `d54cdb8753c269c0f8d9a12dfcc92a1e` | `aacd360c215aa2b75e7357a9f5e3adc6` | 0 |
| defense+500 | 28950000010 | 2061560661 | `8a85b2516e18d5224731dc6e273c7757` | `3f3bc053a1b9d0ca5d64b4b74d98f5da` | 0 |
| presnap+500 | 29753051940 | 2068515120 | `97eea86f07a74e540c02ac7cfccae62c` | `9eca2a40b567661d45185df772455250` | 32512 |
| presnap+1500 | 30751926220 | 2073884273 | `5f425e5c608bce8b44c1263b7bf17ff7` | `9cacc7b473a989ff016e66f9157d824b` | 32512 |
| presnap+2500 | 31751265680 | 2079253743 | `5f425e5c608bce8b44c1263b7bf17ff7` | `4b044883351a6fb90851dc2dc6e8211a` | 32512 |
| presnap+3500 | 32751012570 | 2084646703 | `5f425e5c608bce8b44c1263b7bf17ff7` | `5c64a4559c9d416e1ab48840f96b981b` | 32512 |
| presnap+4500 | 33753691940 | 2090016220 | `5f425e5c608bce8b44c1263b7bf17ff7` | `e241698ace9c313c03d7f1baea2adc6e` | 32512 |
| presnap+5500 | 34752557730 | 2095384524 | `5f425e5c608bce8b44c1263b7bf17ff7` | `7ed858f14e6f3bca3fd83b5787756ef5` | 32512 |
| presnap+6500 | 35751425320 | 2100753008 | `5f425e5c608bce8b44c1263b7bf17ff7` | `268b127a598a20761e625cba6dffd000` | 32256 |
| presnap+7500 | 36751008470 | 2106139783 | `5f425e5c608bce8b44c1263b7bf17ff7` | `7e2ffe4cda2b9bb964045e4107456b0e` | 32512 |
| presnap+8500 | 37754321150 | 2111516241 | `5f425e5c608bce8b44c1263b7bf17ff7` | `bb54d2266e6fe7735a1122db2861de9e` | 32512 |
| presnap+9500 | 38753189500 | 2116884801 | `5f425e5c608bce8b44c1263b7bf17ff7` | `762e751d7d07008c69cd6a215e7b8fc8` | 32512 |
| presnap+10500 | 39752051430 | 2122252719 | `5f425e5c608bce8b44c1263b7bf17ff7` | `963f1dfe558e1e322a20aab8a54b2953` | 32512 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| camp | wait_frame | 25550000000 | 1970852683 | 439 |
| offense | wait_frame | 27830000010 | 2060929876 | 670 |
| defense | wait_frame | 28450000010 | 2061559491 | 10 |
| presnap | wait_frame | 29251016880 | 2065815614 | 191 |

## Scene: save and open

    python fixtures/run.py fixtures/nfl-football/save-open.plan.json \
        --setup depth8 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** the title scene's `NFL.EXE` and `depth8` setup
  (100000 cycles), then the mouse. On the title, at fixed times: File,
  New, Preseason Game and OK, OK for Denver as the home team, and Los
  Angeles Raiders and OK as the visitors. Then Continue on the stadium,
  North at the coin toss, and Cancel in the dialog for the first
  offensive play. On the field: File, Save as, the name `fixture` and
  OK. Then File, Open, one click on FIXTURE in the Games list and OK,
  Cancel in the play dialog that the opened game shows, and File, Exit,
  OK to "Exit NFL Football?" and Yes to "Save game in progress?".
- **What it shows:** the game's saves and loads, and its way out. Save
  as writes `C:\NFL\FIXTURE.GAM` and puts "fixture" in the window's
  title. The Open dialog lists it under Games, with nothing under
  Leagues, and OK opens it: the title says "FIXTURE" and the game is
  back at its first offensive play. The two message boxes of File, Exit
  open and take their clicks, through CTL3D's hook on them (#4594), and
  the game ends at the `C:\NFL>` prompt.
- **Setup:** `depth8.conf`, with `C:\NFL` as the game's setup left it:
  no saved game (`.GAM`) and no league (`.LGE`). The Open dialog lists
  both, so another saved game there can take the place in the Games
  list that the plan clicks, and a league fills the Leagues list.
- **Waits:** `stadium`, `field` and `field2` (the field after Cancel),
  `saveas` and `open` (the dialogs), `saved` (the field with the new
  title), `exitask`, `savegame` and `prompt` are pictures that stay
  until the next click. `dialog1` and `dialog2` are the two play dialogs
  with 33 on their clock, which stays about a second; Cancel comes
  400 ms after each, so the field's play clock stops at the same value
  in every run. `cointoss` is one picture of the coin toss: the
  referee's call of who receives, with the flag at one point of its
  wave. No picture of that screen stays, as the flag waves and the call
  gives way to North and South by itself, so North comes 2 s after
  `cointoss`.
- **Timing:** the game's random choices follow the tick count: the
  title's helmets, and the stadium's attendance. With `game_fixes=none`
  the game gets Windows 98's 1 ms ticks: the title shows other helmets,
  the stadium says 57151 in place of 67261, and the `stadium` wait isn't
  met. So the scene repeats only on a build that gives the game the same
  ticks at the same emulated times, and a change to them shows as that
  wait's timeout.
- **Limits:** no league: the Leagues list stays empty, so the scene
  doesn't show #4017, where a click on a league opened the saved game.
  The Open dialog's LB_SETCURSEL with FFFFh (#4694) goes to that empty
  list, which has nothing selected whether FFFFh is read as -1 or as
  65535: the scene runs #4694's code, and nothing it shows depends on
  it.

### Results

Main at 3c2294fd7, a release build whose cargo `-v` output shows
rust-dos compiled from a checkout of that commit. Two runs are identical
at every stop and wait (`compare.py --repeat`), and `FIXTURE.GAM` is in
the run's overlay of C: afterwards.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1924399814 | `2d823ed0623ba6ff3793a4eea7a38d04` | `16d652bf4cb2313826e64d6eda01c3c5` | 2779 |
| 21000 | 21000000010 | 1930220221 | `5114c54d58e6c6c1f30fbfeaa91f4a21` | `e9e8c4fc7b2df8d3b982f0cb63ea08a8` | 0 |
| 23000 | 23000000010 | 1930244545 | `4e9dc63f3ff1db970791dc2eed3dd768` | `ec65f47cd51252889c978e1e77c569ee` | 0 |
| 23500 | 23500000010 | 1930259858 | `b4588ab4411ec2c355fc7b8607727c4d` | `d1597463253d42f65b245bf21f09152e` | 0 |
| 25500 | 25500000010 | 1930311755 | `13d447a8b8ecfd2fa9c0b9ca8d746da3` | `7555cc81d2a3b828c85b6f7b804feb1f` | 0 |
| 27500 | 27500000010 | 1930939409 | `a0ea863b224a31a95fe8c1f603731ea4` | `175c9e476ff1e51c3f13e22aeeb4c11a` | 0 |
| 28000 | 28000000010 | 1930945241 | `9a0d81f4205a92deeb2dae2fd9a9f94f` | `a7f14020f95c2d246b5c0203ac352ad2` | 0 |
| stadium+500 | 28900000000 | 1981787537 | `a5f726516cdd521ecadde859f7fdbc36` | `a91552eac93af817c82789e9b72e7f03` | 7175 |
| cointoss+400 | 31410005460 | 2042021350 | `723e9e60cc2d87ea3a184492cc75e47b` | `c325638c80e1d0fd0fbf96866a1e7672` | 5637 |
| cointoss+2000 | 33010000000 | 2075678460 | `60c94054fe7ca8ae607844997b39f040` | `6deca3e70e1738a469cae3babb7b71f3` | 0 |
| dialog1+400 | 36110000010 | 2161004984 | `c28792930806107703371ee0da72af78` | `2147b289d27c99fa8528ac239bc5588f` | 0 |
| field+400 | 38592780860 | 2181704615 | `e53b43234745496e807e44c59229a849` | `5b416e83985f51686cf3a708a7dcbc8f` | 25088 |
| field+1400 | 39590000010 | 2182172052 | `1f8b799d863b1f4a792dbcebb3565e09` | `be8510f6e2bc920e29decb40eedd6041` | 0 |
| saveas+400 | 40110000010 | 2182189955 | `cf8fc2040ffddfd5d5382adce27b7fbb` | `2410202020ec9f84e7cd985aa2f2f675` | 0 |
| saved+400 | 42381282550 | 2195777056 | `a8593512e892a7ce9c6727d0f25f3979` | `9870b6314db1e346df695d85af8bdd35` | 0 |
| saved+1400 | 43380000010 | 2196244410 | `e0bb56d2ab6b2ed421340e2b1953996e` | `2bcc91a4b5650fe9efed143a9476f069` | 0 |
| open+400 | 43900000010 | 2196262502 | `6bac26de74d5c15d14907dd238c0c70c` | `08097bc24fa02cfde1e6bf4531dcd192` | 0 |
| open+1400 | 44900000010 | 2196267496 | `6f3519afbeeb7f13ebd68f3563acf49b` | `4f2d186bf38fd9e62c065ebcb85aaa74` | 0 |
| dialog2+400 | 46870000010 | 2207448847 | `2df5cb9b5d614e7f02c5e7d06d9e40d7` | `f5160a1e199d8bc9514206f2259ed6da` | 12032 |
| field2+400 | 50456015050 | 2235666465 | `64e6010880fc6aa34f89498bae6a9662` | `7c3d305cd6f2ac1e083b3366394a854f` | 25088 |
| field2+1400 | 51453000010 | 2236103207 | `b533cb1dd40896493ab07a95d50bc539` | `41ffaa67cd380b4195f844552a578be7` | 0 |
| exitask+400 | 51970000010 | 2236117320 | `89ec8a6c9ef39de789a7effdf018d054` | `e53df4d8e9385f75406beabf67d19348` | 0 |
| savegame+400 | 52490000010 | 2236141006 | `210ccab25444dee8d0fa388e09641a24` | `843ffa215c1018b1668933f77307cd29` | 0 |
| prompt+1000 | 53610000010 | 2236161882 | `6020a44fc232546edd54f85f6bdb3394` | `cf60d4965d7fdb420fb55c6bd2703da9` | 0 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| stadium | wait_frame | 28400000000 | 1931788212 | 289 |
| cointoss | wait_frame | 31010002270 | 2033792556 | 2000 |
| dialog1 | wait_frame | 35710000010 | 2161004065 | 2590 |
| field | wait_frame | 38190090940 | 2179045094 | 1970 |
| saveas | wait_frame | 39710000010 | 2182189019 | 10 |
| saved | wait_frame | 41980010600 | 2193144912 | 1620 |
| open | wait_frame | 43500000010 | 2196261566 | 10 |
| dialog2 | wait_frame | 46470000010 | 2207447928 | 1460 |
| field2 | wait_frame | 50053104140 | 2233002013 | 3073 |
| exitask | wait_frame | 51570000010 | 2236116384 | 10 |
| savegame | wait_frame | 52090000010 | 2236140087 | 10 |
| prompt | wait_frame | 52610000010 | 2236160648 | 10 |

## Reference: the helmet animation on Windows for Workgroups 3.11

How long the helmet animation after the Konami logo shows on Windows
for Workgroups 3.11 on a 486DX2-66, in 86Box. #4730's game check
compares rust-dos's span with this one. The files are in `wfw311/`.

    sh wfw311/build.sh
    rust-dos-lock exclusive --wait 600 --name nfl-wfw311-span -- \
        python wfw311/capture.py --box 86BOX_EXE --machine MACHINE \
        --installed DIR --runner wfw311/NFLRUN16.EXE --out OUT
    python wfw311/span.py OUT/changes.txt

The span is a timing measurement, so `capture.py` runs alone on a
quiet machine, under the run lock taken exclusive (AGENTS.md, "The run
lock"); exit code 3 means it didn't run.

- **The machine:** a kept 86Box 6.0 machine (build 9001): Lucky Star
  LS-486E, Intel 486DX2 at 66 MHz with the dynamic recompiler, 32 MB,
  S3 Trio64 PCI with S3's Windows 3.1 driver 1.70.04 at 640x480 and
  256 colours, the disk on the board's IDE at 86Box's `1997_5400rpm`
  speed, no sound card. MS-DOS 6.22 and WfW 3.11 (English OEM) as
  their setups left them, with SMARTDrive and 32-bit file access.
  `MACHINE` is its folder (`86box.cfg`, `nvr/`, the disk image), which
  `capture.py` copies to `OUT` and never changes. Each log's header
  gives the XXH3-128 of its `86box.cfg` and disk image.
- **The game:** `DIR` is the folder NFL's setup installed to C:, as
  for the scenes above, checked against `files.json`. `capture.py`
  writes the files of its `NFL\` folder to `C:\NFL` on the copy's disk.
- **What runs:** `NFLRUN16.EXE` (`nflrun16.c`, built with Open Watcom
  2.0 by `build.sh`; XXH3-128 `78410b5cf18e22406bdb8ea864ffac87`) is
  started from WIN.INI's `run=` line. It waits 20 s, writes "done" to
  `C:\NFLRUN.LOG`, waits 15 s more, starts `C:\NFL\NFL.EXE` in
  `C:\NFL` and ends. No input is given.
- **How it is timed:** once the log on the copy's disk says "done",
  `capture.py` copies the emulated screen's part of 86Box's window
  with BitBlt as fast as it can for 30 s (a grab every 1.1 to 1.2 ms)
  and hashes each grab. It logs every change of that picture with the
  host's time, and the time of the grab before, between which the
  change came, and at each change copies 86Box's toolbar, which shows
  its speed. 86Box runs with Qt's display scaling off
  (`QT_ENABLE_HIGHDPI_SCALING=0`), so it draws the screen at 1:1 on a
  host display at any scale, and the hashes are those of the game's own
  pixels. 86Box keeps its machine at the host's pace, so these times
  are the machine's. `helmets.txt` names the 13 helmet frames, the
  game's black window before them and its white window after them;
  `span.py` takes the span from the first picture that shows a helmet
  to the first that shows the white coming, as #4730 counts it in
  rust-dos.
- **Limits:** 86Box puts a new picture in its window only at the
  emulated screen's refresh, 60 times a second, so each edge is seen up
  to one refresh (16.7 ms) after the game drew it, as on a real monitor.
  The grabs read what the host's screen shows, so 86Box's window has to
  stay uncovered and keep its size and place while they run (the script
  stops if the window moves). Nothing checks 86Box's speed: its
  toolbar's speed reading, seen in the script's local pictures of the
  toolbar, was looked at by eye. It changes about once a second, so it
  can miss a short slowdown. The pictures stay outside the repository.

### Results

Six runs from a checkout of a86221351, with 86Box 6.0 (build 9001) and
ROM set 6.0, `NFLRUN16.EXE` with the XXH3-128 above, and the machine's
`86box.cfg` and disk image with the hashes in each log's header. Each
ran alone on a quiet host, under the run lock taken exclusive, with no
cargo, rustc or rust-dos process running at its start or end. Logs are
in `wfw311/results/`. Every run shows the same 13 helmet frames by
hash, with one or two pictures caught while the game drew a frame.

| Run | First helmet picture (ms) | First picture after them (ms) | Span (ms) |
|---|---|---|---|
| 1 | 12851.5 | 13823.2 | 971.7 |
| 2 | 12917.3 | 13888.7 | 971.4 |
| 3 | 12832.2 | 13802.9 | 970.7 |
| 4 | 12864.1 | 13836.4 | 972.3 |
| 5 | 12890.2 | 13862.8 | 972.6 |
| 6 | 12892.2 | 13863.2 | 971.0 |

The span is 970.7 to 972.6 ms, 971.6 ms on average; the grabs place
each edge within 1.5 ms, and no two grabs were more than 6.8 ms apart.
86Box's toolbar read 100% in every run, in its two pictures before the
first helmet frame (about 1.4 s and 0.1 s before it), at both edges and
just after. #4730 quotes 970.9 ms from two earlier runs on the same
machine, which hashed the whole window (#4700), and gives 920.3 ms for
rust-dos with the game fix's Windows 3.1 costs.
