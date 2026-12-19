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
