# Star Wars: Episode I: The Gungan Frontier

## Release and setup

Windows CD, version 1.0, dated April 14, 1999. The disc's volume name is
`GUNGAN_FRNTR`. No patch was installed.

- `--arg disc=FILE` is an ISO image of the disc. It is D:, read-only, as
  a CD-ROM.
- `--arg installed=DIR` is the C: drive as the game's setup left it:
  `Program Files`, `WINDOWS` and `REGISTRY.REG`. A run works on this
  folder through an overlay, so the folder doesn't change.

The setup ran under the built-in Windows 98 SE with the disc as D:. Run
`SETUP.EXE` from `D:\LUCASLEA\THEGUNGA`, choose Typical and keep the
default folder. Let it install the disc's QuickTime 3.0.2 runtime. If
QuickTime's setup reports that `_SETUP.DLL` is missing (#3533), finish
the game's setup and run `SETUP.EXE` from `D:\LUCASLEA\THEGUNGA\QUICKTIM`.
Clear the Read Me and sample movie boxes at the end of QuickTime's
setup, and keep the existing DirectX. The game's options stay at their
defaults.

`files.json` gives the ISO image, the game's program and data files,
and QuickTime's runtime and Indeo codecs in `WINDOWS\SYSTEM`.
`REGISTRY.REG` isn't in it. Another install's registry can differ, and
that can change the results.

## Scene: training-opening

    python fixtures/run.py fixtures/the-gungan-frontier/training-opening.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `Gungan Frontier.exe` from `[autoexec]`. Escape at
  9 s skips the opening logo. The title animates and gives way to the
  main menu by itself, with no input. A click on Training Mission at
  31 s starts the training's opening crawl, and the QuickTime film
  follows it. The scene ends in the film at 140 s, before character
  selection.
- **Setup:** `s3.conf`: the built-in Windows 98 SE, `svga_s3`,
  `pentium_iii` and 128 MB. 150000 cycles, from 1999-06-01 12:00:00.
  `video.adapter` is `svga_s3` at every stop.
- **What it reaches:** the game runs in 640x480x16. QuickTime 3.0.2
  (`QUICKTIME.QTS`, which `/api/win32` lists among the game's modules)
  draws the film into DirectDraw surfaces that it locks: 483
  `DDRAW.Surface_Lock` calls from that module's code in 140 s, counted
  from the `[W32]` lines of the emulator's log and their "more" lines.
  `compare.py` doesn't compare logs, so count them in both runs.
- **Named answers:** `activity.presents` from `/api/status` and
  `active` from `/api/win32`. `activity.presents` stays at 1047 from
  125 s to 140 s, so it doesn't count the film's frames: look at the
  pictures for them.
- **Audio peaks:** each covers the time since the stop before, and the
  first one since the startup pause. The title is silent at 16 s. Equal
  peaks don't show that the sound is the same.
- **Limits:** the click comes at a fixed place and emulated time, after
  the menu has appeared on main. A build that moves the menu past 31 s
  sends the click elsewhere, so look at the pictures. The scene doesn't
  reach the game's play, its saves or its other films.

### Results

Build: main at 09381f1a7, `09381f1a77b11c4d907031c32efed33c62de5ced`.
Two runs gave the same results.

| Stop (ms) | Emulated time (ns) | Instructions | Picture (XXH3-128) | Named answers (XXH3-128) | Audio peak |
|---|---|---|---|---|---|
| 9000 | 9000000003 | 1250064271 | `30be81b1733e760e81b4dc670014c4e9` | `92006375854b9ac8670a7a0aaf35d5ac` | 32768 |
| 16000 | 16000000003 | 2265217669 | `44ea8b736c422a5b272706f7efe7f850` | `a1dfaf075a29a62d0c2d98a2a91a7eb6` | 0 |
| 21000 | 21000000003 | 2988825959 | `464710142d63709b38f105ef4737d060` | `88662585648f9ad639c8bf6d39a4ee4d` | 13715 |
| 31000 | 31000000003 | 4396062723 | `69abcc0b8a4f1fb24f05a3eee9b8df79` | `b31f956df70d68c3342d80266742177b` | 13713 |
| 50000 | 50000000003 | 7069957759 | `4d86bad170f2aad41810efc813cf39fc` | `1831926a7a3ba3b439b46d4b8b8644da` | 32111 |
| 95000 | 95000000003 | 13316762489 | `eab8ee0c904d815029331d7e6fe4d55b` | `ee2348e62103600c8fed6ab39b43b628` | 31922 |
| 125000 | 125000000003 | 17509316379 | `914e8603e13a1b73f6424f3cf6ab6b19` | `25d449ae734d4f925b54f473416e683c` | 32768 |
| 140000 | 140000000003 | 19565664166 | `3f6c49082f7b9d93ded13b186290a6af` | `25d449ae734d4f925b54f473416e683c` | 32763 |

## Scene: quicktime-readme

    python fixtures/run.py fixtures/the-gungan-frontier/quicktime-readme.plan.json \
        --setup quicktime-setup --exe RUST-DOS --work WORK --name NAME \
        --arg blank=DIR --arg disc=FILE

Use the original Gungan Frontier ISO and an empty folder for `blank`.
This starts the disc's bundled QuickTime 3.0.2 installer from power-on
with built-in Windows 98 SE, S3 Trio, Pentium III, 128 MB and 150000
cycles. The installer uses the default full install. On the final page,
the plan clears the sample movie option and leaves Read Me checked.
The installed `readme.wri` contains RTF even though it ends in `.wri`.

The 45.2 s stop on main `d8778aae4f55a4df41922748fb909f3c87e1363d`
shows "Unable to launch Write.exe". Its picture's XXH3-128 is
`3b6e3f43b18446346fa165ac1b88527f`. On build
`32282784fec2bfb12ce67e2ea2ed1d0a79bfc59e`, the installer launches the
viewer and the text introducing QuickTime is visible. Its picture's
XXH3-128 is `99b5f4f95f92c2748b13458329810763`. The earlier stops
match.
