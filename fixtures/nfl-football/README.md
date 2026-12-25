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
- **The click for the snap** holds the button for 120 ms. `NFL.EXE`'s
  window procedure sets a byte at WM_LBUTTONDOWN and clears it at
  WM_LBUTTONUP, and a play goes on, and looks at the byte, only when the
  game's clock has moved on. That clock adds what GetTickCount gained, so
  it moves once in 54.925 ms, and the debug server's usual press of 50 ms
  can fall between two of its steps.
- **Limits:** one play. The commentary after it waits for a click,
  which a build that stalls never gets to.

### Results

Main at ef8732bb9, a release build, with the fix and with
`game_fixes_off=nfl-football-win31-ticks`. Two runs with the fix are
identical at every stop and wait. The waits are met in both, up to 100 ms
apart, as the game's frames fall at other times.

With the fix the ball is snapped, the play runs in `play01` to `play04`,
and from `play05` the commentary is up. Without it, `presnap` is the same
picture as with the fix, and from `play01` to `play10` every shot is one
picture: the view has moved to the ball and both teams stand in formation
on the line. The title's helmets differ between the two, as in the title
scenes.

With the fix:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1809624885 | `29a2b91bfb2f20aadccd0fa38f7fcdbe` | `3617ad42a55335406909635acae69f5b` | 2662 |
| 21000 | 21000000010 | 1815132342 | `3e9947ed18c3bc2634f604521abaff64` | `d3a7e6252693a180f2526d095f3bcfc8` | 0 |
| 23000 | 23000000010 | 1815155548 | `2f31b34da9fb17aed99d654fa853b1cb` | `b18586ce8209a0d52fe2f87905db076d` | 0 |
| 25000 | 25000000010 | 1815202549 | `4b0d534b89fadffdf27974c8b707a9b4` | `795050747a40d1b40b1f713201178eae` | 0 |
| camp+500 | 26000000000 | 1889179344 | `616936fe9b427ccdb73c4b689c47b311` | `7a194accf2010f999e01ca7e9717c5c5` | 0 |
| camp+1500 | 27000000010 | 1894664853 | `7525e938600d7bfa736425e03c0258b7` | `24717d9887ee2c69ee079b2020c1bc5c` | 0 |
| offense+500 | 28340000010 | 1930895872 | `fd94b114826b570f323b3b895e9bf2c0` | `e77cd61d7b4ea48bea9d975fdefd6e46` | 0 |
| defense+500 | 28970000010 | 1931525508 | `1bdbbaa8ed273002a0275e9e06a40994` | `55a50d3257731e49f7f4afd08d2a5fa3` | 0 |
| presnap+500 | 29761675830 | 1938818457 | `0a4609aadc5014f1efcbda6893e8d3c9` | `5d7386e1e23d18dea39a34ed832f27ea` | 32512 |
| presnap+1500 | 30763042340 | 1946138890 | `d0630c168b963b7b1dbb12bc21574159` | `acdeb1605f9379f9683f0bd20ffe2f0c` | 32512 |
| presnap+2500 | 31763039330 | 1953122160 | `56505b312fd61b5f3bbffc2c1fca8d95` | `a0159697f9a95a51e807a3811bcef776` | 8192 |
| presnap+3500 | 32761985120 | 1959592329 | `1c25242f4a899d0f085ab76cb17e516e` | `935adf641d81020ca8402fb25f52b64d` | 32768 |
| presnap+4500 | 33760719200 | 1966075337 | `420f4db3ff58511432ee52cfa7dc495c` | `d05346e9f4aebf35f8c23d4a19097bac` | 18176 |
| presnap+5500 | 34760000010 | 1968768078 | `82b94154ba85edb529db8ded085adf0c` | `21c1e1611363936a5aa26e1115c70999` | 0 |
| presnap+6500 | 35760000010 | 1968770401 | `82b94154ba85edb529db8ded085adf0c` | `0180b4dd925008fcc27f5d5c90c4656d` | 0 |
| presnap+7500 | 36760000010 | 1968772707 | `82b94154ba85edb529db8ded085adf0c` | `6d531c1519b79022da78623e25056855` | 0 |
| presnap+8500 | 37760000010 | 1968775013 | `82b94154ba85edb529db8ded085adf0c` | `5e0a94f996c7452fe98e9e83e0272e3d` | 0 |
| presnap+9500 | 38760000010 | 1968777319 | `82b94154ba85edb529db8ded085adf0c` | `43863015c1ce525ee7653706c8e724f8` | 0 |
| presnap+10500 | 39760000010 | 1968779625 | `82b94154ba85edb529db8ded085adf0c` | `a5793e0036c855c3aaebed32419ee201` | 0 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| camp | wait_frame | 25500000000 | 1843841034 | 389 |
| offense | wait_frame | 27840000010 | 1930894719 | 730 |
| defense | wait_frame | 28470000010 | 1931524355 | 20 |
| presnap | wait_frame | 29260324870 | 1935697636 | 180 |

With `game_fixes_off=nfl-football-win31-ticks`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1919785598 | `087a41c4a2ff46f0e8296201b78972f9` | `d5391d21902a6dbd1041d35453ca6f43` | 2705 |
| 21000 | 21000000010 | 1925506683 | `675d4c4cdcaae0f5b88ec29ebd259369` | `918971f79611df467433754dede722c7` | 0 |
| 23000 | 23000000010 | 1925529889 | `07c793f067cce85eb810be077442f3ea` | `dca1defe43d7a4c7ba44d7a3390ae41b` | 0 |
| 25000 | 25000000010 | 1925576890 | `b92ccb1bd750b1aea2412edf4af6afd7` | `4784034dd94f9c2df966b7995781d71c` | 0 |
| camp+500 | 25960000000 | 2003799530 | `616936fe9b427ccdb73c4b689c47b311` | `d8edf52187797402a14eda632a3dc572` | 0 |
| camp+1500 | 26960000010 | 2009584459 | `7525e938600d7bfa736425e03c0258b7` | `894a3bc44a041be88a899617fc7c53a7` | 0 |
| offense+500 | 28250000010 | 2045817947 | `fd94b114826b570f323b3b895e9bf2c0` | `6412188593441df88adc60a6a329e52c` | 0 |
| defense+500 | 28870000010 | 2046447562 | `1bdbbaa8ed273002a0275e9e06a40994` | `8a7ac5ed2b5cbb81caf4e8af66edb9b0` | 0 |
| presnap+500 | 29673052840 | 2053402036 | `0a4609aadc5014f1efcbda6893e8d3c9` | `d60c284bf178edc726813775053c764d` | 32512 |
| presnap+1500 | 30671927120 | 2058771189 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `9973402315a7004abe7d60855811e112` | 32512 |
| presnap+2500 | 31671265680 | 2064140644 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `447bd81bb4f1eebcc46fd4c59d69da91` | 32512 |
| presnap+3500 | 32671012570 | 2069533604 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `a6bf2e33423982d3149d3065a16fc352` | 32512 |
| presnap+4500 | 33673692840 | 2074903136 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `e5069a9c7bb655e5ad63391cc878c1f2` | 32512 |
| presnap+5500 | 34672558630 | 2080271440 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `5774fa855be9b4c79f89533272e619a3` | 32512 |
| presnap+6500 | 35671426220 | 2085639924 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `b92c21d9f3117102e132624de4f1d8e8` | 32256 |
| presnap+7500 | 36671008470 | 2091026684 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `e5d442823aae3273c7492c1573babc91` | 32512 |
| presnap+8500 | 37674321150 | 2096403142 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `ed12e72c38c6b17a122a1f6d87a22fcf` | 32512 |
| presnap+9500 | 38673190400 | 2101771717 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `0de0971108050ed948a6e6edd2502334` | 32512 |
| presnap+10500 | 39672052330 | 2107139635 | `fc72fffc2b8f5aacd18d9da9318f14bf` | `ac1d9573c8a928ad2cab0eab9bdd2116` | 32512 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| camp | wait_frame | 25460000000 | 1955767532 | 349 |
| offense | wait_frame | 27750000010 | 2045816794 | 680 |
| defense | wait_frame | 28370000010 | 2046446409 | 10 |
| presnap | wait_frame | 29171017780 | 2050702530 | 191 |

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
  in every run.
  `cointoss` is one picture of the coin toss with "Denver Broncos,
  choose to defend..." and its two buttons, with the flag at one point of
  its wave. No picture of that screen stays, as the flag waves, so North
  comes 2 s after `cointoss`.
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

Main at ef8732bb9, a release build. Two runs are identical at every stop
and wait, and `FIXTURE.GAM` is in the run's overlay of C: afterwards.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000000 | 1809624885 | `29a2b91bfb2f20aadccd0fa38f7fcdbe` | `3617ad42a55335406909635acae69f5b` | 2662 |
| 21000 | 21000000010 | 1815132342 | `3e9947ed18c3bc2634f604521abaff64` | `d3a7e6252693a180f2526d095f3bcfc8` | 0 |
| 23000 | 23000000010 | 1815155548 | `2f31b34da9fb17aed99d654fa853b1cb` | `b18586ce8209a0d52fe2f87905db076d` | 0 |
| 23500 | 23500000010 | 1815170085 | `770a9ca55328af758dbc4693ac7f24b6` | `a366102dd6fdbec290f9de857aeb07c3` | 0 |
| 25500 | 25500000010 | 1815221982 | `ed1e9a5bbfe2bf8932c4856efed7f4ce` | `7a227dafb58ce5e2072b9d07dedf0770` | 0 |
| 27500 | 27500000010 | 1815849614 | `a24748c1d4c8e1158225bc3a9f3e9d6c` | `b44e86e566c3440922a2396374d2608b` | 0 |
| 28000 | 28000000010 | 1815855446 | `ab88ed32fa071e814352a2741f6d5f3e` | `b9674c0ef32fc15bf107bafbc7beca50` | 0 |
| stadium+500 | 28900000000 | 1866284522 | `cb106a7fd635267a99714182902a20b4` | `e1bc84327e4bf76a4968dc16f9e63dbb` | 6672 |
| cointoss+400 | 33470000000 | 2001111994 | `e4d429a0c281c66c366a48ccaaf6faf8` | `2006a0892a1871285db5c2d781d6ca33` | 5752 |
| cointoss+2000 | 35070000000 | 2154322989 | `058c97d0023faf13c42f2270e97566d8` | `0925e2420281a746e5d5ad6e2ea0a1da` | 0 |
| dialog1+400 | 39180000010 | 2237866454 | `4b8f2175ce525d00d4932836042f3eb7` | `2918c093b67f449b2e0af117337073d1` | 12032 |
| field+400 | 40405821110 | 2250271772 | `be49b2c7e172825ab943867c623a7404` | `95dddad01e87b4f40380eb7693fba2a0` | 25088 |
| field+1400 | 41403000010 | 2250695597 | `baad9208f0acff3b459500ddd2f5d6c7` | `d28f664b377c4aa1dec0996603ed5db3` | 256 |
| saveas+400 | 41920000010 | 2250713493 | `b7f12fe8551f48833e9e44836ffb3105` | `adc60bed3dbf45b6185ef67165e5cdc9` | 0 |
| saved+400 | 43091513570 | 2256987454 | `d464f7c2e9f24e9b256540f726a9ddef` | `7fabe8de5b6b880c7b19fe816d2022e0` | 0 |
| saved+1400 | 44090000010 | 2257454807 | `579aaa7b0183f74921f8b3e97f560774` | `57e41ef4b3dc88c5c12c64e0c0e10525` | 0 |
| open+400 | 44610000010 | 2257472899 | `58eaabc40b3e6f28e4c01ecdef334f71` | `2bce2799f2c6ce06a6eb8d8885ff0e95` | 0 |
| open+1400 | 45610000010 | 2257477893 | `b7667ba14104a61b42a2b5c1df4cbbdc` | `9f8488f0414c91f3385e3754668c57b8` | 0 |
| dialog2+400 | 46540000010 | 2268528863 | `e1b36bd8d62cb60ded6a723a04d1b38b` | `e05adacf7d6cc192d2993f909e56ecc1` | 0 |
| field2+400 | 47483987490 | 2279148106 | `963a61eeb334bbceea822235184a0e90` | `9112b025474b9d446fdf8eba128aae28` | 25088 |
| field2+1400 | 48481000010 | 2279553664 | `96e8c0665cdb4f8e51511fd77e7e6be8` | `64081c5e7709c7a561747e95d2b1b481` | 18176 |
| exitask+400 | 49000000010 | 2279567781 | `202468edbc44727786d69b98e8cfdd5a` | `c3207e0a880623155cb2d609742c091e` | 0 |
| savegame+400 | 49520000010 | 2279591467 | `5c96a0acc71145d6b61ca822831b3f12` | `6b435c96e43e9b7a46a8f0f8660ac1fc` | 0 |
| prompt+1000 | 50640000010 | 2279612343 | `6020a44fc232546edd54f85f6bdb3394` | `83538a4d699bf6ddf5461e03e97fe783` | 0 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| stadium | wait_frame | 28400000000 | 1816285197 | 289 |
| cointoss | wait_frame | 33070000000 | 1962750661 | 4060 |
| dialog1 | wait_frame | 38780000010 | 2237865535 | 3600 |
| field | wait_frame | 40003011100 | 2247600242 | 713 |
| saveas | wait_frame | 41520000010 | 2250712557 | 10 |
| saved | wait_frame | 42690003670 | 2254352520 | 520 |
| open | wait_frame | 44210000010 | 2257471963 | 10 |
| dialog2 | wait_frame | 46140000010 | 2268527944 | 420 |
| field2 | wait_frame | 47081076810 | 2276483677 | 431 |
| exitask | wait_frame | 48600000010 | 2279566845 | 10 |
| savegame | wait_frame | 49120000010 | 2279590548 | 10 |
| prompt | wait_frame | 49640000010 | 2279611109 | 10 |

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
