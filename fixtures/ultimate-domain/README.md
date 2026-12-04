# Ultimate Domain (1994)

## Release and setup

The CD release by Microids, one data track, English. The game's own
version is unknown: neither the game nor its files show one, and no
patch is applied. The game was installed to C: in rust-dos, with the
default machine, by the disc's own `D:\INSTALL.BAT` (Microids'
installer, version 1.1), into `C:\DOMAIN\`. The installer asks only for
the drive and the folder, and nothing about sound. The game itself runs
from `C:\DOMAIN\DOMAIN.EXE` and reads the disc for its films and speech.

`files.json` has the XXH3-128 of `DOMAIN.EXE`, `ULTIMATE.BAT`,
`GENESIA.INI` and `SETUP.CFG` as the installer wrote them, and of the
disc's CUE sheet and image.

- `--arg game=DIR` is the installed drive C: (the folder that holds
  `DOMAIN\`). The run puts an overlay on it.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:.

## Scene: new-game

    python fixtures/run.py \
        fixtures/ultimate-domain/new-game.plan.json \
        --setup default --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `DOMAIN.EXE` from `[autoexec]`. The intro plays to its
  end, which the game doesn't let a key cut short. The plan waits for the
  title screen (`title`: an instruction at linear 29010h, which the game
  runs as the title comes up), and presses Space 3 s later. It waits for
  the options screen's mode (`options`), and 3 s later clicks BEGIN and
  NEW GAME. 8 s after `options`, Enter takes the default name. It waits
  for the map's mode (`map`), and from there clicks the PLAYER 1 bar at
  5 s, the middle of the world map at 10 s (which zooms to the player's
  island), right-clicks the message at 16 s and clicks the hourglass,
  which runs the seasons, at 16, 22, 28 and 34 s. Each click is a move, a
  press 200 ms later and a release 150 ms after that.
- **Setup:** `default.conf`: the default machine (486, 16 MB, SVGA,
  SB16 at 220h and GUS), 50000 cycles, from 1994-10-01 12:00:00. The
  picture comes from the VGA, checked at every stop.
- **What it reaches:** a real-mode game that uses EMS, so it runs in
  virtual-8086 mode under the built-in monitor; mode 13h for the intro,
  mode 0Dh for the options screen and mode 0Eh (EGA 640x200, 16
  colours) for the map, which the game draws through the sequencer's
  map mask and the graphics controller; the INT 33h driver calling the
  game's event handler (2162:03E5, mask 7Fh) directly, with INT 74h left
  at the BIOS's F000:11A0. The named answers are `program`, `cpu_mode`,
  `video.name`, `pic.imr`, `pic.irr` and `mouse.event_handler` of
  `/api/status`, the interrupt table of `/api/ivt`, and
  `idle_skip.proofs`, `skipped`, `failures`, `modelled` and `failed_by`
  of `/api/stats`.
- **Limits:** the game isn't played past the first few seasons, and
  nothing is built, fought, saved or loaded. The intro takes 153 s of
  emulated time, so a run takes several minutes. The `title` wait is an
  address with no code bytes, which holds only while DOS loads
  `DOMAIN.EXE` at the same segment. A change to the conventional
  memory's layout moves the game's code: the wait then times out, or
  ends early at whatever instruction lands at 29010h, and the input after
  it reaches another screen, which the pictures and the later waits show.
  Record the wait again for such a change. The wait's hook keeps the
  machine on the interpreter until the title, which costs nothing here:
  at 77c2c456 the recompiler took none of the game's code in play
  (`dynrec.blocks` 0 with `core=auto`). Enter on the name page and the
  hourglass clicks are at fixed times after their waits, which leave the
  game seconds more than it needs at 50000 cycles.

### Results

Build: main at 77c2c456. The pictures show the intro at 5 s, the
title at `title`+3 s, the options at `options`+3 s, the name page at
`options`+8 s, the players box at `map`+5 s, the world map at
`map`+10 s, the island with the game's "no raw materials" message at
`map`+16 s, and the island through the seasons from `map`+22 s to
`map`+50 s. A run from a checkout of 5d8d84dc gave these results.
Three earlier runs of the same build, with the plan as it was before
5d8d84dc, which saved fewer answers, gave the same times, instructions,
pictures, peaks and waits.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000010 | 43244657 | `50b08f9d7562dc9658bb2311c4575bc7` | `39b10b702f9d08caba2818abe78e80ac` | 0 |
| title+3000 | 156360006350 | 7330869942 | `b2e2be6374f015c6cbf000cd9ec2a1ed` | `234d859c89175a890ff92959d53038aa` | 29679 |
| options+3000 | 159760000810 | 7350793660 | `632dc3839eab3af0b90379c806663604` | `aeac5fa4b8c0c9c655e89c3e694d8aa7` | 5797 |
| options+8000 | 164760001250 | 7398592835 | `6d4d9004033463beb7bbe4075e85ec13` | `761ece40d0e4ed5553fd7efe466b9c28` | 6111 |
| map+5000 | 170220000010 | 7650306861 | `f33161378e5d0708414abe575581863c` | `024df7df5c029ce502813027a3a80cf2` | 13839 |
| map+10000 | 175220000010 | 7849545082 | `e33c63ee7a2c6acec5169244bee27711` | `0e9b7c7666681cf31b3c5c3827370a3f` | 12821 |
| map+16000 | 181220000270 | 8084973325 | `078502e9378103f98bda93729238d62f` | `3533cae964e92869dd2718da06bf14a4` | 11759 |
| map+22000 | 187220000010 | 8316447565 | `8f1b861ff0322e89ef5278315005160f` | `e0538a1677bbfbb733ac46ca939b3f27` | 12945 |
| map+28000 | 193220000710 | 8547475056 | `053e957ed81402f707700c696610554e` | `9e093581945171facea09d29004adf0b` | 13039 |
| map+34000 | 199220000010 | 8779113359 | `4f8fb91f8b8cc06ec822775934424a1a` | `3b473aa8f5b8a64eca0243ada05bc0de` | 13140 |
| map+50000 | 215220000010 | 9395803041 | `445fc3dcea10e80dddc9b7bc01970da5` | `d53a5ee0323f82018e41e24a436106b7` | 13857 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_address | 153360000050 | 7317799506 | 148350 |
| options | wait_mode | 156760000010 | 7333136394 | 319 |
| map | wait_mode | 165220000190 | 7401699687 | 379 |

Build: #2894 at b939a63e, which charges the accesses to video memory at
the card's bus speed (#2885), going by the commit that is built into the
program, with its `cargo -v` log checked by `tools/build_origin.py`. The
game draws mode 0Eh through the planes, whose writes take the card's bus
time: from `map` to `map`+10 s the game runs 27% fewer instructions. The
pictures are the same up to `map`+5 s. From then on the game is a few
seconds behind main's: at `map`+10 s main already shows the "no raw
materials" message, which the branch shows by `map`+16 s. The later
pictures show the same screens, with the weather's particles and the
sleeping marker elsewhere. Main at 4fb6dfc2 gave the results of 77c2c456
above.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000010 | 42752279 | `50b08f9d7562dc9658bb2311c4575bc7` | `39808ccbbb540f3744277cae92978f54` | 0 |
| title+3000 | 156370041250 | 7263430979 | `b2e2be6374f015c6cbf000cd9ec2a1ed` | `373dff61e70abff745c20854b769bfb4` | 29664 |
| options+3000 | 159770000350 | 7280555132 | `632dc3839eab3af0b90379c806663604` | `bf0c876f44fb5d5f8814de2713f300c7` | 5849 |
| options+8000 | 164770004170 | 7326212744 | `6d4d9004033463beb7bbe4075e85ec13` | `f626db9d5cda36a5288a715479201471` | 6111 |
| map+5000 | 170220000010 | 7575807712 | `f33161378e5d0708414abe575581863c` | `ab6603a5df0147122efe932faf0500ab` | 13859 |
| map+10000 | 175220000010 | 7657246869 | `76d39c4463256d8c00272f7b1a6ec2e2` | `768fd9dfebc7ada4353767ff99ec7b7d` | 12824 |
| map+16000 | 181220000250 | 7746562578 | `787cac1f128a0f7b3e3d5d72669c6c48` | `d625f152629720770b180bcf009ba188` | 11772 |
| map+22000 | 187220000290 | 7835099763 | `2dd17194033050e79316f0af40472390` | `9d0499bf205495297df1cac8c7ee5010` | 12949 |
| map+28000 | 193220000010 | 7923229371 | `02b173c13da57d3155a35b6fd2498432` | `a37c249e90d026451a47075863b510c9` | 13030 |
| map+34000 | 199220000110 | 8011689174 | `968ce217030d46b218ebc5fb7d706c45` | `e58e3bb03b19c7e4abfc9fbfb0b74ef8` | 13175 |
| map+50000 | 215220000010 | 8246988667 | `caa4d0a433bf3cadb2190444474351b6` | `b8f8baad9079d93a4eb3c55a56c9d734` | 14072 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_address | 153370000630 | 7258634101 | 148360 |
| options | wait_mode | 156770000450 | 7265640742 | 319 |
| map | wait_mode | 165220199330 | 7329296389 | 370 |
