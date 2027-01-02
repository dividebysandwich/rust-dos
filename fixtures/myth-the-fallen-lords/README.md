# Myth: The Fallen Lords

## Release and setup

The CD release of 1997, installed from the disc on the built-in Windows
98 SE, then patched with Bungie's official 1.3 patch and Project Magma's
unofficial 1.5 update (`MythTFL_15_Update.exe`, components as offered).
The main menu shows "v1.5 http://www.projectmagma.net - Build 264". 1.5
adds an OpenGL renderer, which is its default on a ToadForce and the
renderer this scene uses. The 1.5 installer keeps the 1.3 program as
`Myth_TFL_old.exe`.

- `--arg game=DIR` is that install: the folder that was C: in the
  machine, with `PROGRAM FILES\MYTH_TFL`, `WINDOWS` and `REGISTRY.REG`.
  No run of the game has written to it. It is C: with an overlay, so a
  run changes nothing in it. The game opens `TAGS\ARTSOUND.GOR` (about
  320 MB), `TAGS.GOR` and `SCRAP.GOR` for writing, and writes only
  `SCRAP.GOR` in this scene, so a run copies that file (about 15 MB)
  into its own overlay. The overlay copies a file up at its first
  change (#2661).
- `--arg disc=FILE` is the disc's cue sheet, with its bin file next to
  it. It is D:, a CD drive. The films are read from the disc.

`files.json` gives the XXH3-128 of `MYTH_TFL.EXE`, `MCLIENT.DLL`,
`SMACKW32.DLL`, `UBER.DLL`, `MODULES\TCPIP.DLL`, `REGISTRY.REG`, the
game's data (`TAGS\TAGS.GOR`, `SCRAP.GOR` and `ARTSOUND.GOR`), the 17
tags that 1.3 and 1.5 add under `TAGS\LOCAL` (`.256`, `BINA`, `MESH` and
`STLI`), and the disc's cue and bin. It also checks that `TAGS` has none
of the files that the game writes there on its first start: `LOCAL.GOR`,
`PRIVATE.GOR`, and the preferences `LOCAL\PREF\PROGRESS` and
`LOCAL\PREF\SOUND`.

## Scene: crows-bridge

    python fixtures/run.py fixtures/myth-the-fallen-lords/crows-bridge.plan.json --setup toadforce --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** `MYTH_TFL.EXE` from power-on, through the logos and
  the intro film. A click at 60 s skips what is left of the film, and the
  plan waits for the main menu's picture (`menu`). 2 s later a click on
  New Game starts the campaign, and the plan waits for the campaign
  map's picture (`map`). The briefing of the first mission, Crow's
  Bridge, scrolls by, and a click 55 s after the map ends it. The
  mission's opening film plays, and the mission starts with the bridge
  in view: thralls come over the bridge towards the player's archers
  and warriors, who stand where the mission puts them. The last stops,
  110 to 150 s after the map, show that battle starting. No orders are
  given.
- **Setup:** `toadforce.conf`: the built-in Windows 98 SE, `pentium_ii`,
  128 MB, a ToadForce drawn with OpenGL (checked at every stop). It takes
  none of the game's fixes (`game_fixes=none`). 112500 cycles, from
  1995-04-11 12:34:56. The named answers are `video.toadforce.commands`,
  `activity.flips` and `activity.presents`; each stop also saves the
  sound's peak.
- **What it reaches:** the game draws through the built-in OPENGL32,
  which the ToadForce takes as transformed draws: 472,027 draws and
  1,008 presents in the 40 s from 110 to 150 s after the map (about
  11,800 draws a second at 25 frames a second). Nearly all of them come
  from arrays: the log (`windows_call_log=collapsed`) counts 769,773
  `glDrawArrays` calls in the whole run against about 2,500 `glBegin`,
  `glVertex` and `glEnd` calls. Textures go up with `glTexImage2D` and
  `glTexSubImage2D`. The films and menus go through DirectDraw (`Lock`,
  `BltFast`), the sound through DirectSound, and the input through
  DirectInput.
- **Limits:** the units take no orders, so the scene has no explosions,
  spells or formations. At 112500 cycles the battle draws about 25
  frames a second; the game caps itself at 30.

Results with main at 585597ae. Up to the map+95000 stop (`level`) the
pictures come from DirectDraw. From there on the host's GPU draws them
through OpenGL, so their hashes can differ on another GPU or driver:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 30000 | 3371149756 | `1604ac288159b780c1f51d4e83f2bad3` | 24728 |
| 60000 | 6743261231 | `735334fb4a52e9e643d806ae3f491e41` | 19703 |
| menu+2000 | 6981288140 | `b7198ef3a30db255f2f38da274551fbc` | 15096 |
| map+55000 | 13413815339 | `fcc9d06728bd7ee821b3bfb83f3acc2d` | 24618 |
| map+70000 | 15089722758 | `85ccb5725ced376548461e5f6b3a6040` | 22886 |
| map+95000 | 17851178145 | `851f39bb1234c47a0b3c8ca8aa4f8a95` | 18522 |
| map+110000 | 19505292103 | `0a7c70d541e19039613c1cf58fd35ccd` | 2813 |
| map+120000 | 20607965385 | `49b1bbcf7061eb95db049b6f24a44f85` | 2339 |
| map+130000 | 21710729087 | `0c4b8902d70d930cfa7dde7094ca0bd3` | 3084 |
| map+140000 | 22813416896 | `4208e13f9e5f8e23d2c625979d4e1ffe` | 3317 |
| map+150000 | 23916096417 | `03f794980191551f5c0ad5d99463e010` | 4802 |

| Wait | Emulated time (ns) | Instructions |
|---|---|---|
| menu | 60120000003 | 6756318922 |
| map | 64340000003 | 7227250633 |

## Scene: crows-bridge-3dfx

    python fixtures/run.py fixtures/myth-the-fallen-lords/crows-bridge-3dfx.plan.json --setup voodoo3 --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** the same mission in the 3Dfx mode. From power-on, a
  click at 60 s ends the intro film, and the plan waits for the main menu's
  picture. It opens Preferences, picks 3Dfx in the list of renderers,
  presses OK, and waits for the menu again (`menu-again`), where it starts a
  new game. A click ends the briefing 55 s later, the mission's film plays,
  and the mission is on the screen from 95 to 130 s after `menu-again`. At
  120 s the view moves back, to the trees south of the bridge.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE with its desktop of
  800x600, `pentium_ii`, 128 MB, a Voodoo 3 drawn by the CPU, with the game
  fix `myth-tfl-15-3dfx`. The log says whether the fix patched the program
  or isn't for this file. A build from before the fix refuses the setup's
  `game_fixes` line, so run it from a copy without that line. 112500
  cycles, from 1995-04-11 12:34:56.
- **What it shows:** what the fix does. With it the mission has its ground
  with light and shadows, the panel at the top and the map, as 1.3 has them
  (`fixtures/myth-the-fallen-lords-1.3`). Without it (a copy of the setup
  with `game_fixes=none`) the ground is black, the panel and the map are
  missing, and the picture is cut off on the right and at the bottom. The
  game does the same with 3dfx's own driver 4.11.01.1151 on Windows 98 SE
  with a Voodoo 3 in 86Box.
- **Limits:** the units take no orders.

Results with this fix's commit 3460e7d90 (`compare.py --table`). The CPU
draws the pictures, so they repeat on other hosts:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 30000 | 3257664526 | `0bd2dd5b4e82a93913c4e134149e6aa7` | 24671 |
| 60000 | 6540318746 | `f89d2a8f4d27d1ecec4d3371c41a6b11` | 19685 |
| menu+2000 | 6774902076 | `53e3cb287f51fe331a132d7e280dab29` | 14950 |
| preferences+1000 | 6915664760 | `2a792eecd489cff84dc54c065275fdeb` | 19505 |
| preferences+2000 | 7023824852 | `3205d7d27cfd9c93cf632d8e5d23f85e` | 16588 |
| menu-again+2000 | 7305773954 | `8c1bd01e0858e209e4e09f972e66e36d` | 14528 |
| menu-again+55000 | 12244937278 | `78a28b584e1191aad9371bae06d6240c` | 24613 |
| menu-again+95000 | 16383497129 | `62d5a9e3fa586b9422f0b7877f651a5a` | 19277 |
| menu-again+110000 | 17752361963 | `1ef581dfe7b7615840f2c1634cabc193` | 4458 |
| menu-again+120000 | 18675415827 | `5ee1b948f05d51124c1d0fcf51295f63` | 4304 |
| menu-again+130000 | 19608468033 | `75cc2b499e760d22dbaa38af27a4bec9` | 3617 |

| Wait | Emulated time (ns) | Instructions |
|---|---|---|
| menu | 60149622616 | 6552173162 |
| preferences | 62612984598 | 6803287787 |
| menu-again | 65330992510 | 7080909963 |
