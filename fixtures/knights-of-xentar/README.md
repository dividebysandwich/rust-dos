# Knights of Xentar (1994)

## Release and setup

The CD release, installed with the CD's own `INSTALL` on rust-dos into
`C:\GAMES\XENTAR`, with a Sound Blaster Pro at 220, DMA 1, IRQ 7, and
Wide Screen. Its version is unknown. `files.json` has the XXH3-128 of
`KX.EXE`, `KX.BAT`, the install's `INSTALL.CFG` and the CD's `.iso`.

- `--arg game=DIR` is the installed C: drive's folder, with
  `GAMES\XENTAR`. It is C: in the machine, with an overlay.
- `--arg disc=FILE` is the `.iso` of the CD, which is D:.

The game runs in real mode, in mode 12h with the CRTC set to 400 lines
(Wide Screen) and 16 colours. Its menus take the mouse.

## Scene: title-newgame

    python fixtures/run.py fixtures/knights-of-xentar/title-newgame.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `KX` from power-on, which starts `KX.EXE` with no
  arguments, since DOS runs an `.EXE` before a `.BAT` of the same name.
  The install's `KX.BAT`, which starts `KX.EXE E`, doesn't run, and
  whether the game does anything different without the `E` isn't known.
  Enter every 2 s from 20 to 100 s through the intro's pages, a click at
  screen (320,295) at 112 s and Enter at 116 s, both in the intro. A
  wait for the title menu's frame (`title`, met at 118.92 s on main at
  dbd336288), then 1 s later a click on Start a New Game. A wait for the
  name prompt's frame (`name`), then 1 s later Enter, which keeps the
  game's own name for the hero, Desmond. Stops at 3, 8, 13 and 18 s
  after the prompt.
- **Setup:** `dos.conf`, the default machine (`svga`, checked at every
  stop; a 486 and a Sound Blaster 16, which the game drives as a Sound
  Blaster Pro). 20000 cycles, from 1994-12-01 12:00:00.
- **What it reaches:** the intro, the title menu with its three buttons,
  the name prompt, and the first town scene, where Desmond's first lines
  show in the dialogue box. The named answer `program` is `KX.EXE` at
  every stop, and `video.mode` is 18 (12h).
- **Limits:** the intro's input is at fixed times; only the title menu
  and the name prompt are waited for. The click at 112 s and the Enter
  at 116 s skip the intro's last pages: in a run without them, the title
  menu hadn't come by 126 s.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000250 | 261226136 | none | `2231450c78017c9ff4057ee0e00126a2` | 20681 |
| 22000 | 22000000000 | 270042038 | none | `2231450c78017c9ff4057ee0e00126a2` | 20549 |
| 24000 | 24000000000 | 309537108 | none | `2231450c78017c9ff4057ee0e00126a2` | 20331 |
| 26000 | 26000000000 | 349021704 | none | `2231450c78017c9ff4057ee0e00126a2` | 21165 |
| 28000 | 28000000700 | 363120596 | none | `2231450c78017c9ff4057ee0e00126a2` | 5567 |
| 30000 | 30000000450 | 380761393 | `819e9195d0a632bcd48fc22fac588fc9` | `2231450c78017c9ff4057ee0e00126a2` | 4416 |
| 32000 | 32000000000 | 392497885 | none | `2231450c78017c9ff4057ee0e00126a2` | 24762 |
| 34000 | 34000000000 | 431986100 | none | `2231450c78017c9ff4057ee0e00126a2` | 23450 |
| 36000 | 36000000000 | 471149730 | none | `2231450c78017c9ff4057ee0e00126a2` | 24382 |
| 38000 | 38000000850 | 497063704 | none | `2231450c78017c9ff4057ee0e00126a2` | 23883 |
| 40000 | 40000000000 | 512004001 | none | `2231450c78017c9ff4057ee0e00126a2` | 4620 |
| 42000 | 42000000150 | 519795430 | none | `2231450c78017c9ff4057ee0e00126a2` | 19122 |
| 44000 | 44000000000 | 553272958 | none | `2231450c78017c9ff4057ee0e00126a2` | 23692 |
| 46000 | 46000000050 | 584188831 | none | `2231450c78017c9ff4057ee0e00126a2` | 22906 |
| 48000 | 48000000000 | 594092672 | none | `2231450c78017c9ff4057ee0e00126a2` | 5688 |
| 50000 | 50000000000 | 606656968 | none | `2231450c78017c9ff4057ee0e00126a2` | 4490 |
| 52000 | 52000000000 | 634587194 | none | `2231450c78017c9ff4057ee0e00126a2` | 22647 |
| 54000 | 54000000050 | 664056309 | none | `2231450c78017c9ff4057ee0e00126a2` | 23403 |
| 56000 | 56000000000 | 676070346 | none | `2231450c78017c9ff4057ee0e00126a2` | 4460 |
| 58000 | 58000000200 | 686547785 | none | `2231450c78017c9ff4057ee0e00126a2` | 4818 |
| 60000 | 60000000000 | 718130006 | none | `2231450c78017c9ff4057ee0e00126a2` | 23037 |
| 62000 | 62000000050 | 754691124 | none | `2231450c78017c9ff4057ee0e00126a2` | 22565 |
| 64000 | 64000000100 | 760162170 | none | `2231450c78017c9ff4057ee0e00126a2` | 4857 |
| 66000 | 66000000100 | 777299673 | none | `2231450c78017c9ff4057ee0e00126a2` | 4168 |
| 68000 | 68000000000 | 801146845 | none | `2231450c78017c9ff4057ee0e00126a2` | 23304 |
| 70000 | 70000000000 | 840648474 | `91c3b256cdd6055c96b5b3b4b0127589` | `2231450c78017c9ff4057ee0e00126a2` | 23570 |
| 72000 | 72000000750 | 847580565 | none | `2231450c78017c9ff4057ee0e00126a2` | 5850 |
| 74000 | 74000000550 | 864080253 | none | `2231450c78017c9ff4057ee0e00126a2` | 5424 |
| 76000 | 76000000000 | 882872617 | none | `2231450c78017c9ff4057ee0e00126a2` | 23525 |
| 78000 | 78000000000 | 922352111 | none | `2231450c78017c9ff4057ee0e00126a2` | 23489 |
| 80000 | 80000000200 | 936525955 | none | `2231450c78017c9ff4057ee0e00126a2` | 16186 |
| 82000 | 82000000000 | 953282941 | none | `2231450c78017c9ff4057ee0e00126a2` | 4253 |
| 84000 | 84000000000 | 966057329 | none | `2231450c78017c9ff4057ee0e00126a2` | 22366 |
| 86000 | 86000000000 | 1005226525 | none | `2231450c78017c9ff4057ee0e00126a2` | 20805 |
| 88000 | 88000000000 | 1044704995 | none | `2231450c78017c9ff4057ee0e00126a2` | 21369 |
| 90000 | 90000000000 | 1083829371 | none | `2231450c78017c9ff4057ee0e00126a2` | 22431 |
| 92000 | 92000000000 | 1122899481 | none | `2231450c78017c9ff4057ee0e00126a2` | 22201 |
| 94000 | 94000000000 | 1146689269 | none | `2231450c78017c9ff4057ee0e00126a2` | 21760 |
| 96000 | 96000000550 | 1163276504 | none | `2231450c78017c9ff4057ee0e00126a2` | 4168 |
| 98000 | 98000000950 | 1169569659 | none | `2231450c78017c9ff4057ee0e00126a2` | 16300 |
| 100000 | 100000000000 | 1207132175 | none | `2231450c78017c9ff4057ee0e00126a2` | 22006 |
| 108000 | 108000000350 | 1292217065 | `0df80cf872eb827630782d344fa8a2e2` | `2231450c78017c9ff4057ee0e00126a2` | 22117 |
| 112000 | 112000000000 | 1330078025 | none | `2231450c78017c9ff4057ee0e00126a2` | 22704 |
| 114000 | 114000000800 | 1345723004 | `4d26eb35a97019c3c964012629402fab` | `2231450c78017c9ff4057ee0e00126a2` | 5629 |
| 116000 | 116000000750 | 1351875460 | none | `2231450c78017c9ff4057ee0e00126a2` | 24140 |
| title+1000 | 119920000000 | 1392484039 | `00f059c71df9c98ec5938d87a2f1da94` | `2231450c78017c9ff4057ee0e00126a2` | 5530 |
| name+1000 | 121550000000 | 1423681190 | `93ab752d2dbc12b024a4f9bd5f8cafae` | `2231450c78017c9ff4057ee0e00126a2` | 5490 |
| name+3000 | 123550000800 | 1438872192 | `d9ddda149a4f1472297405c02931ce81` | `2231450c78017c9ff4057ee0e00126a2` | 5244 |
| name+8000 | 128550000400 | 1519432351 | `5e25e4ae2287288b9d817edf7d58c189` | `2231450c78017c9ff4057ee0e00126a2` | 23569 |
| name+13000 | 133550000000 | 1613909206 | `5e25e4ae2287288b9d817edf7d58c189` | `2231450c78017c9ff4057ee0e00126a2` | 23144 |
| name+18000 | 138550000000 | 1704458071 | `9b2ed13e191f5f854227b3d49fcd18dc` | `2231450c78017c9ff4057ee0e00126a2` | 22037 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 118920000000 | 1373173359 | 2839 |
| name | wait_frame | 120550000000 | 1404445809 | 520 |
