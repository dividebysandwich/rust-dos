# Hardcore 4x4 (1997)

## Release and setup

TNN Motor Sports Hardcore 4x4 (Gremlin Interactive), the European CD.
The game's exact version is unknown. The XXH3-128 of the program, of
its settings file and of the disc image are in `files.json`. Nothing
else in the install is, so another install can give other results.

- `--arg game=DIR` is the folder that the install is in: C: in the
  machine, with `Program Files\Gremlin Interactive\Hardcore 4x4` in
  it.
- `--arg disc=FILE` is the game's CUE sheet, with its eight tracks
  beside it, which is D:.

## Scene: bgm-volume

    python fixtures/run.py \
        fixtures/hardcore-4x4/bgm-volume.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `4X4.EXE`. From the title menu it opens Options and
  Game Setup, and sets MUSIC from OFF to CD AUDIO (Enter, Right,
  Enter), which starts the CD's music. Back in Options, from 52 s, it
  takes SFX VOLUME and then BGM VOLUME to their lowest (Enter, Left 30
  times 300 ms apart, Enter, for each). At 90 s it takes BGM VOLUME to
  its highest the same way, with Right. Its input ends there.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software (the menus don't use it), `pentium_ii`, 64 MB, the install
  as C: with an overlay, and the disc as D:. 150000 cycles, from
  1998-06-01 12:00:00. The audio peak is saved at every stop.
- **What it reaches:** the game's mixer (#2808). It opens it with
  `mixerOpen` and `MIXER_OBJECTF_HMIXER`, and BGM VOLUME sets the CD
  audio line's volume with `mixerSetControlDetails`. The peaks of the
  stops at 90 s (from 82 s) and 112 s (from 104 s), which have no
  input, are the CD music at BGM VOLUME's lowest and highest, with the
  sound effects at their lowest. Where the game
  has no mixer, BGM VOLUME says N/A and the keys don't change it.
- **Limits:** the peaks show whether the slider changes how loud the
  music is, and no more. The stops whose time had key presses hold the
  menu's own sounds too. The game's menus run in a window on the
  desktop in this setup.

### Results

Two runs, one of each build. Main: 49a44836 (XXH3-128 of the program
`fef6c40762f8569795a9acf71da909f4`), where BGM VOLUME says N/A. The
branch of #2808 at 1c15c589 (`7b1b2159ca5efc335f41ba4cce50cf09`),
where it is a slider. The CD plays track 8 at every stop from 46 s
(`audio.cd`), in both.

| Stop (ms) | Main: peak | Main: picture | Branch: peak | Branch: picture |
|---|---|---|---|---|
| 20000 | 32768 | `2bd696908426f6147484b60dbf699efd` | 32768 | `2bd696908426f6147484b60dbf699efd` |
| 30000 | 12800 | `3ea12a08bde3dba78612a621f3188fe1` | 12800 | `17e1f23d4a99325abf0af4a0464a2122` |
| 38000 | 12800 | `bcb52fdd13177af08fee9a78cd51d441` | 12800 | `bcb52fdd13177af08fee9a78cd51d441` |
| 46000 | 12800 | `6550cc784fac84030753f7d0698b793a` | 12800 | `6550cc784fac84030753f7d0698b793a` |
| 52000 | 19082 | `c4bd15cd15f79294fa4ff35a850cc934` | 15157 | `bd4c936a4e2259ecc969b8e44196d007` |
| 82000 | 16660 | `e21c2ca71f56869f408524da6b7ded27` | 15021 | `e6b12c6be4409f8d9788238930bcf52a` |
| 90000 | 12824 | `e21c2ca71f56869f408524da6b7ded27` | 0 | `7f8edf1b92850b33d30960857da67d2d` |
| 104000 | 12886 | `e21c2ca71f56869f408524da6b7ded27` | 11363 | `d0ff887cf1acdc88d0c36e398227e5f4` |
| 112000 | 12685 | `e21c2ca71f56869f408524da6b7ded27` | 12682 | `d0ff887cf1acdc88d0c36e398227e5f4` |

On the branch, the music is silent from 82 to 90 s, with BGM VOLUME
at its lowest, and as loud as on main from 104 to 112 s, at its
highest. On main the slider can't be moved, and the music plays at
the same level throughout.

## Scene: quit-fade

    python fixtures/run.py \
        fixtures/hardcore-4x4/quit-fade.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `4X4.EXE`. From the title menu it sets the screen
  mode to 3DFX ACCELERATOR in Options, Game Setup and Screen
  Resolution, goes back to the title menu and starts a one-player race
  with the defaults. Then ten times: from the race's start it holds Up
  (the accelerator), steers left for 0.8 s and right for 0.8 s, drives
  on for 1.3 to 4.6 s, lets go of Up, pauses with Esc, picks QUIT with
  Down, and at the next frame (a wait for the frame's clock code at
  004383A0) quits with Enter. 8 s after each quit, Enter on the main
  menu starts the next race. The last stop is at 480 s.
- **Stops:** in each race, two pictures of the truck driving, each at
  the next frame after a wait (2.5 s after the accelerator goes down,
  and after the steering). A breakpoint at the quit's call of the
  palette fade (00423F3D) records ECX, the fade's divisor. 6 s after
  each quit, a picture of where the game is.
- **Setup:** `game.conf`, as in the scene above, at 300000 cycles, from
  1998-06-01 12:00:00. At that speed the pause menu runs at 60 frames
  a second, and the quit's divisor is 0 when the frame before it was 3
  of the game's 5 ms clock steps long.
- **What it reaches:** the quit's fade (#2809). Where ECX is 0 at a
  quit, the fade divides by 0 at 00420D47 unless the game fix
  `hardcore-4x4-quit-fade` patched the program: the game stops with a
  divide error and the runtime's message box, and the waits after it
  time out.
- **Limits:** the stops show the truck driving, ECX at each quit and
  where the game is after it, and nothing of the fade itself.

### Results

Main: 49a44836 (XXH3-128 of the program
`fef6c40762f8569795a9acf71da909f4`). The branch of #3002 at 924d2a99
(`8f27eb26bb1605e9370812cebc820df6`). Both runs have the same
pictures, times and answers up to the first quit's breakpoint.

In every race on the branch the truck drives: lap 1 of 2, the race
clock running, the rev counter up and the view moving between the two
pictures. At the quits:

| Quit | Breakpoint (ns) | ECX | Main, 6 s later | Branch, 6 s later |
|---|---|---|---|---|
| 1 | 107800558406 | 0 | divide error at 00420D47, the game ends | main menu |
| 2 | 143901272293 | 4 | | main menu |
| 3 | 182837993600 | 4 | | main menu |
| 4 | 220289981646 | 0 | | main menu |
| 5 | 257041308770 | 0 | | main menu |
| 6 | 295577652763 | 4 | | main menu |
| 7 | 332612581213 | 0 | | main menu |
| 8 | 372033092083 | 0 | | main menu |
| 9 | 408450771030 | 0 | | main menu |
| 10 | 446570055430 | 0 | | main menu |

On main the run is incomplete: the wait in the second race times out
after the divide error. On the branch the run is complete, and its
last picture, at 480 s, is the main menu
(`f94d9907465035862d0cc61f570ba0d4`). Each of its seven quits with
ECX 0 would have stopped the game on main.

The plan changed after those runs: it presses Down 32 times to reach 3DFX
ACCELERATOR, since a Voodoo3 lists more screen modes ("Scene: race"
below). One run of the new plan on the branch of #5507 at 80caaeda8
(XXH3-128 of the program `6a9f2b9d3a72a1f2ac9b49cae7a75a83`), which has
the fix, is complete, with the truck driving in every race and the main
menu 6 s after every quit. Seven of its ten quits have ECX 0:

| Quit | Breakpoint (ns) | ECX |
|---|---|---|
| 1 | 107800558406 | 0 |
| 2 | 143917954576 | 4 |
| 3 | 182837993600 | 4 |
| 4 | 220306664726 | 0 |
| 5 | 257041308770 | 0 |
| 6 | 295577652763 | 4 |
| 7 | 332629264296 | 0 |
| 8 | 372033092083 | 0 |
| 9 | 408450771030 | 0 |
| 10 | 446570055430 | 0 |

## Scene: race

The race's plan sets the game's screen mode to 3DFX ACCELERATOR in its
options each time, so the race draws through the built-in GLIDE2X.DLL.

    python fixtures/run.py \
        fixtures/hardcore-4x4/race.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `4X4.EXE`. From the title menu it opens Options,
  Game Setup and Screen Resolution, picks 3DFX ACCELERATOR, goes back to
  the title menu, picks 1 Player Game and starts a race with the
  defaults. From 95 s the plan holds Up for 14 s. The stops go to 110 s.
- **Setup:** `game.conf`, the built-in Windows 98 SE, a Voodoo3 drawn in
  software (checked at every stop), `pentium_ii`, 64 MB, the install as
  C: with an overlay, and the disc as D:. 150000 cycles, from 1998-06-01
  12:00:00.
- **What it reaches:** the title menu at 20 s, the options from 36 s to
  64 s, the title menu again at 70 s, the main menu of a one-player game
  at 78 s, and the starting line at 95 s. The truck drives from 95 s,
  and stops at a rock face before 105 s. The card counts 1,081,676
  triangles by 95 s and 1,656,031 by 110 s (`video.voodoo.triangles`).
  The game draws every triangle of the race with one state: fbzMode
  `0x0009_4779`, fbzColorPath `0x0C00_2425`, alphaMode `0x0004_511D`,
  fogMode 0 and TMU 0's textureMode `0x0C26_1BCF`, with one texture
  unit. On a Voodoo Graphics (`machine=svga` and `voodoo=true` in place
  of `svga_voodoo3`) it draws with the same registers.

### Results

Build: the branch of #5507 at 80caaeda8 (XXH3-128 of the program
`6a9f2b9d3a72a1f2ac9b49cae7a75a83`). One run. DirectDraw lists 48 modes
on the Voodoo3 there, 32 of them with 8 or 16 bits, which the game shows
before 3DFX ACCELERATOR. The two plans that pick it press Down 32 times
for it. The four pictures from 95 s on are those of main at 15aabb65e,
where it took 13.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 20000 | 20000000383 | 592075159 | `52e6d869efa403384bbe3778412b80ae` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 36000 | 36000982430 | 2261075643 | `c589a196a5bf1edde1503a2b8a9c8fdd` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 44000 | 44000340390 | 3039207113 | `a2e9386a490d5b1eed51103be22d658e` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 49000 | 49000000003 | 3547772263 | `f916a27921fc6bb5c56a9c8705f8165d` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 58000 | 58001890323 | 4513475683 | `62bc057bdfa5ba1139b1f1d7b221a36c` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 64000 | 64000000003 | 5081201445 | `7a77b36eea089741355a240ba7f7d67d` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 70000 | 70000000003 | 5760024975 | `c651a3691cfdefd75929122b772c4392` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 78000 | 78000000003 | 6788298063 | `134591842cfcc40a709f994886d60c14` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 95000 | 95005156723 | 9060567301 | `ac9169878ed87dc4bbf6f2dcd548a648` | `c7a78733d189f1d7561e84d228fdebec` |
| 100000 | 100000000003 | 9530382854 | `8c9b8d2336c8fa1a238a4c5960e7576d` | `b98f20a4c2a6ac7cb8e88b201a46c039` |
| 105000 | 105000000003 | 10041005696 | `d6d6df8a821e0617905d3326ed78adea` | `ef6dd6b6a77e07e658029389348f4702` |
| 110000 | 110002634890 | 10456828274 | `45cb8aa107754e9ad42c171cf6618d07` | `862a50125af419c5890e25f0c6fd556a` |
