# Giants: Citizen Kabuto 1.4

## Release and setup

The release is 1.4 (GOG's, without its launcher), going by "GIANTS 1.4
UPDATE" in the `history.txt` installed with it. The game's own DirectX 7
`gg_dx7r.dll` takes the place of GOG's DirectX 8 one. The XXH3-128 of
the files that the scene depends on is in `files.json`.

`--arg game=DIR` is a folder that has the game in `GIANTS`, and that is
C: in the machine. The game also needs these values of
`HKEY_USERS\.Default\Software\PlanetMoon\Giants` in the registry:
`DestDir` and `SrcDir` as `C:\GIANTS`, and `Language` as `9`. The
built-in Windows keeps its registry in `C:\REGISTRY.REG`, so set them up
in that file of `DIR` before the run. That file isn't in `files.json`,
so the runner doesn't check what it holds.

## Scene: beach-inland

    python fixtures/run.py \
        fixtures/giants-citizen-kabuto/beach-inland.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `GIANTS.EXE`. The plan makes a new player, `bench`,
  and starts a single-player game. It presses Escape at 200 and 240 s,
  turns the view with four mouse moves from 256 to 262 s, and holds W
  for 6 s at 276 s. The last stop is at 284 s.
- **Setups:** `toadforce` (a ToadForce drawn with OpenGL) and `voodoo3`
  (a Voodoo3 drawn in software, for which `--setup voodoo3` takes the
  place of `--setup toadforce`). The renderer is checked at every stop.
  Both have the built-in Windows 98 SE, `pentium_ii`, 256 MB, and the
  game as C: with an overlay. 150000 cycles, from 2000-12-01 12:00:00.
- **What it reaches:** the new player's name at 109 and 119 s, the main
  menu at 134 s, the opening cut scene at 199 s, the first mission's
  objectives at 215 and 239 s, and its beach at 255 s. The mouse moves
  turn the view to a group of palm trees, shown without input from 266
  to 276 s. W then takes the player off the top of a slope (280 s) and
  down to the edge of the water (284 s). The two setups show different
  moments of it. At 70 s, when the plan presses Enter for the first
  time, the ToadForce shows the player menu, and the Voodoo3 is still
  loading the game ("Loading Giants..."). By 284 s, the ToadForce
  counts 2,388,262 draws, 8,256 flips and 94,144,487 primitives
  (`video.toadforce.commands`), and the Voodoo3 60,359,093 triangles
  (`video.voodoo`).
- **Limits:** the plan's input is at fixed emulated times, so a build or
  a setting that changes the game's speed can send it at another point:
  look at the pictures. It isn't known whether the Enter at 70 s does
  anything on the Voodoo3. The registry file isn't checked (see above).
  `[autoexec]` starts with `CLS`, and the results depend on it: see
  below. The Voodoo3 pictures have a striped shadow at 215 and 239 s,
  striped and dotted patches of the ground from 266 to 276 s, and dots
  at the player's feet and on a hill at 284 s. #2401 is a similar
  report. It hasn't been compared with these pictures.

### Results: `toadforce`

Build: main at 405c7409. Two runs gave the same results, with the
runner at 39032634, which didn't set `RUST_DOS_VOODOO_THREADS`. One run
from a fresh checkout of 8754a728, with its runner, which sets it to
`0`, gave them too. This setup has no Voodoo card (`video.voodoo` is
null), so the value doesn't apply.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 70000 | 70000000003 | 10240515784 | `f9fdfec8dcee3ecf348fb07704e7ae76` | `ef6197f549c8861aff2ccfc178df9e37` |
| 100000 | 100000000003 | 12414385162 | none | `ddc8e716e3e083ed29a7c74af84112d0` |
| 109000 | 109000000003 | 13763750579 | `891bed4b5f3a419720e094d98b6880c0` | `3321df640548e8b572bbaa1c8497122e` |
| 110000 | 110000000003 | 13913679292 | none | `714d955b43a419eab017fafbcdd0890f` |
| 119000 | 119000000003 | 15263005502 | `4ba78124ef2420276084e6ca1be4c47e` | `3d379d10d182705e5752b658ab309689` |
| 120000 | 120000000003 | 15412934644 | none | `cd01bb59c9a45dfd660ad370eb229631` |
| 134000 | 134000000003 | 17511332011 | `e5c83bc88f9253501aaa74b2af37a436` | `1dfd7207a22996ad1a2c21c53bc5499b` |
| 199000 | 199000000003 | 26394526316 | `649c27251f06fe3c578f7891d92e078d` | `06cbda08d614028a398f895d54e88a03` |
| 200000 | 200000000003 | 26537987016 | none | `01dc39dc540942d39cdb269dbaf4b6ea` |
| 215000 | 215000000003 | 28775690385 | `f5969af2cf4215f3a9ec114fe34ee06c` | `2a278cf192b2473dba69bdac904dd965` |
| 239000 | 239000000003 | 32368311171 | `887cd7f0596f6e949dd66e7e099cfc73` | `007be9eae0c025878290abba31ab077a` |
| 240000 | 240000000003 | 32518002113 | none | `d1e32337be79971d6c510586e28e6de9` |
| 255000 | 255000000003 | 34760983297 | `8a0432f743c921ae51b3e19112bc5fc0` | `47b19f9573253007b474cf65cb7396ce` |
| 256000 | 256000000003 | 34910527089 | none | `36c3f96d29c0efbf6a32e9113c7c2c7d` |
| 258000 | 258000000003 | 35209476637 | none | `47961a4d2507c90dcf22549a76956200` |
| 260000 | 260000000003 | 35508239498 | none | `798695958506584c1ff75e3d99f75846` |
| 262000 | 262000000003 | 35806952021 | none | `1c2e03967ad172447c743124ecd6e7b2` |
| 266000 | 266000000003 | 36404846372 | `0977128203573c050b282f7365589911` | `db5fa1a5a9e5275c3f6b2da93c83cb16` |
| 271000 | 271000000003 | 37152223815 | `51407f6a478f08832825e13455413114` | `9d019b3620e30bfbfd5ba7e076cd3710` |
| 276000 | 276000000003 | 37899617255 | `190e3d52e928e0d14e420ba3d4e19e01` | `de50b3d7adfcd08d0a197f8ed7bdb89d` |
| 280000 | 280000000003 | 38497449406 | `6be5a7cefd63496efc2d83d3d15bec41` | `08bcdfdd09c630aab2a39a0a21daf6e5` |
| 284000 | 284000000003 | 39095239931 | `a8c9e77bbbd95471e9d4d7f6c5a15a9e` | `15a3b644782a61a3b29c095da57533d5` |

These differ from the older results (two runs on 56b960b0, whose
configuration had no `CLS`) in the instruction count, the card's command
counts and the picture at all 13 stops that the older records have. The
emulated times and the renderer are the same. The older records have
nothing for the other nine stops, which only send input. For example,
they have 2,385,215 draws, 8,279 flips and 94,448,533 primitives by
284 s.

One private run on 405c7409, with this scene's plan, left out only `CLS`
(and the runner's check that requires it). It gave the older results in
everything compared, at all 13 stops, so taking out `CLS` is enough to
get them back in this setup. It was run once.

### Results: `voodoo3`

Build: main at 405c7409, with `RUST_DOS_VOODOO_THREADS=0`, which the
runner sets. Two runs on one PC gave the same results, with the runner
at e2da22f4. One run on that PC from a fresh checkout of 8754a728, with
its runner, gave them too. That doesn't show that they always repeat,
and the emulator doesn't report its number of workers, so the records
show only what was set.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 70000 | 70000000003 | 10271809027 | `8efb5274e15df02f110c41d14226bb1b` | `bc3e5639d4241bd35a87e64b97df51eb` |
| 100000 | 100000000003 | 12850665717 | none | `20dee9d67649d7a0dcd42687000abeee` |
| 109000 | 109000000003 | 14200103058 | `fae514535ad000d91ba48174eb19b78a` | `efa8122dc1c1daff6ad4699ccab3cd5a` |
| 110000 | 110000000003 | 14350043943 | none | `f060f6ee22a4d13c442e7633821c8e20` |
| 119000 | 119000000003 | 15699478013 | `3eef77147d3e331004f3e7dfc66d737a` | `8f465ab0347a030b889ca85a01489e9a` |
| 120000 | 120000000003 | 15849419215 | none | `07c92b521940292989cf4d18a45e62d5` |
| 134000 | 134000000003 | 17947971301 | `013d5d377caeaf1d99ee69fda5637d09` | `24df114d5fe6846652e863e68ddbf6bd` |
| 199000 | 199000000010 | 26714366394 | `d724469cdda7839ab57b652f95d4659e` | `080dd1598cf53ef66ec76ad69d9d157a` |
| 200000 | 200000000003 | 26852386449 | none | `1e92fa7c0ee101481f00d554f2dc5834` |
| 215000 | 215000000003 | 29090115485 | `a248eb9161f9f98aef81e1bb6f8eb68c` | `0aa8f3254f05e2d0289571026e885e0d` |
| 239000 | 239000000003 | 32682842800 | `c29446b643de0a673c7e123e9e2827d9` | `791e04bdf23d0429baf67677b4033e38` |
| 240000 | 240000000003 | 32832538074 | none | `cfe5df5b0223194a53ca6180efbbbcb8` |
| 255000 | 255000000003 | 35075647683 | `98a755b658e03a80ce6707df0a3c565d` | `c0b263ee77c944a7073484a9e5381e05` |
| 256000 | 256000000003 | 35225195235 | none | `ad019d45b6cecd807c82bedef7021252` |
| 258000 | 258000000003 | 35524161266 | none | `62fe138e2eb89c0bfb2828f6efa67594` |
| 260000 | 260000000003 | 35822934667 | none | `72f440da396ea5c0f0184875a2179f86` |
| 262000 | 262000000003 | 36121621637 | none | `a034ea3aa3fcd4b6dc3abc500992eacc` |
| 266000 | 266000000003 | 36719225051 | `b5c0e07c6eeadad28f21ee89e80a9410` | `7e244b82c9b61f5c49ec51184c14294f` |
| 271000 | 271000000003 | 37466443254 | `7a73973ec96ca6d553de64fd83af2dfe` | `e3a5d03fa6abb8f69c362e271cbb555f` |
| 276000 | 276000000003 | 38213904414 | `1cc327e7aa85387b7bd610542a4059e2` | `52358d7fe5e4a05083a2c64dd517ccfa` |
| 280000 | 280000000003 | 38811757294 | `9a6e329c3c6fe8803073a6e348027df8` | `4c5b591e3494ca56dd19dceff11b04be` |
| 284000 | 284000000003 | 39409590813 | `839e8c4dd6d6e1ac3d12d0e2de14ffef` | `162dd933f56bfaa14614a49470f4bd54` |

Two earlier runs of this scene, on the same build and PC, were played
before the runner set the value, and saved none. The default on that PC
is 4 workers. They match both runs above at all 22 stops: the emulated
times, instruction counts, inputs' times, all the values in
`video.voodoo`, and the pictures. So the value changed nothing that was
compared here. That doesn't rule out the race in #2428.

The results above differ from the older ones (two runs recorded as
56b960b0, whose configuration had no `CLS`) in the instruction count at
all 13 stops that the older records have, and in the card's values and
the picture at 12 of them. The emulated times and the renderer are the same.
The older records name their program by its hash, and nothing separate
ties that program to 56b960b0. They have nothing for the other nine
stops, which only send input. For example, they have 60,469,001
triangles by 284 s.

Two private runs on 405c7409, with this scene's plan, left out only `CLS`
(and the runner's check that requires it). Each was run once:

- **The first** was played before the runner set the worker value, so it
  had the default, and no number was saved. It doesn't match the older
  results. The emulated times, instruction counts, renderer and card
  values are the same at all 13 stops, and so are the pictures at 12
  of them. The picture at 255 s differs in 58 of its 480,000 pixels,
  by up to 91 in a channel. The cause isn't known.
- **The second** had `RUST_DOS_VOODOO_THREADS=0`. It matches the older
  results in everything compared at all 13 stops, the picture at 255 s
  included. Compared with the earlier pair of this scene, it changed two
  things: it had no `CLS`, and it had 0 workers set.

The second was planned after the first one's result. Before it was run,
it was decided that it would be the last. The nine input-only stops
couldn't be compared, since the older records don't have them. Leaving
out `CLS` and setting the value to 0 together gave the older results.
These runs don't show that leaving out `CLS` by itself explains them, or
that the race in #2428 does. The number of workers in the older runs
isn't known either.

It isn't known which part of `CLS` changes the game, or why the game
reacts to it. Each batch line takes emulated time, but no run put
another line in place of `CLS`. These runs don't show which result is
closer to a real PC, and a result that repeats isn't shown to be right.
