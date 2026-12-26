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

- **What it runs:** the install's `KX.BAT` from power-on, which starts
  `KX.EXE E`. Enter every 2 s from 20 to 100 s through the intro's
  pages, a click at screen (320,295) at 112 s and Enter at 116 s, both
  in the intro. A wait for the title menu's frame (`title`, met at
  118.92 s on main at dbd336288), then 1 s later a click on Start a New
  Game. A wait for the name prompt's frame (`name`), then 1 s later
  Enter, which keeps the game's own name for the hero, Desmond. Stops at
  3, 8, 13 and 18 s after the prompt.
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
| 20000 | 20000000000 | 261255124 | none | `2231450c78017c9ff4057ee0e00126a2` | 20688 |
| 22000 | 22000000000 | 270071026 | none | `2231450c78017c9ff4057ee0e00126a2` | 20469 |
| 24000 | 24000000000 | 309566096 | none | `2231450c78017c9ff4057ee0e00126a2` | 20289 |
| 26000 | 26000000000 | 349050692 | none | `2231450c78017c9ff4057ee0e00126a2` | 21231 |
| 28000 | 28000000450 | 363149590 | none | `2231450c78017c9ff4057ee0e00126a2` | 5528 |
| 30000 | 30000000950 | 380790402 | `819e9195d0a632bcd48fc22fac588fc9` | `2231450c78017c9ff4057ee0e00126a2` | 4434 |
| 32000 | 32000000000 | 392526875 | none | `2231450c78017c9ff4057ee0e00126a2` | 24786 |
| 34000 | 34000000000 | 432015090 | none | `2231450c78017c9ff4057ee0e00126a2` | 23444 |
| 36000 | 36000000000 | 471178720 | none | `2231450c78017c9ff4057ee0e00126a2` | 24388 |
| 38000 | 38000000950 | 497092700 | none | `2231450c78017c9ff4057ee0e00126a2` | 23879 |
| 40000 | 40000000000 | 512032995 | none | `2231450c78017c9ff4057ee0e00126a2` | 4621 |
| 42000 | 42000000250 | 519824426 | none | `2231450c78017c9ff4057ee0e00126a2` | 19117 |
| 44000 | 44000000000 | 553301943 | none | `2231450c78017c9ff4057ee0e00126a2` | 23445 |
| 46000 | 46000000100 | 584217815 | none | `2231450c78017c9ff4057ee0e00126a2` | 22877 |
| 48000 | 48000000000 | 594121646 | none | `2231450c78017c9ff4057ee0e00126a2` | 5688 |
| 50000 | 50000000550 | 606685953 | none | `2231450c78017c9ff4057ee0e00126a2` | 4470 |
| 52000 | 52000000000 | 634616155 | none | `2231450c78017c9ff4057ee0e00126a2` | 22662 |
| 54000 | 54000000500 | 664085292 | none | `2231450c78017c9ff4057ee0e00126a2` | 23302 |
| 56000 | 56000000000 | 676099339 | none | `2231450c78017c9ff4057ee0e00126a2` | 4296 |
| 58000 | 58000000000 | 686576794 | none | `2231450c78017c9ff4057ee0e00126a2` | 5199 |
| 60000 | 60000000000 | 718159017 | none | `2231450c78017c9ff4057ee0e00126a2` | 22945 |
| 62000 | 62000000500 | 754720133 | none | `2231450c78017c9ff4057ee0e00126a2` | 22451 |
| 64000 | 64000000450 | 760191179 | none | `2231450c78017c9ff4057ee0e00126a2` | 4968 |
| 66000 | 66000000800 | 777328709 | none | `2231450c78017c9ff4057ee0e00126a2` | 4394 |
| 68000 | 68000000000 | 801175905 | none | `2231450c78017c9ff4057ee0e00126a2` | 23306 |
| 70000 | 70000000000 | 840677534 | `91c3b256cdd6055c96b5b3b4b0127589` | `2231450c78017c9ff4057ee0e00126a2` | 23457 |
| 72000 | 72000000800 | 847609614 | none | `2231450c78017c9ff4057ee0e00126a2` | 5944 |
| 74000 | 74000000550 | 864109341 | none | `2231450c78017c9ff4057ee0e00126a2` | 5425 |
| 76000 | 76000000000 | 882901712 | none | `2231450c78017c9ff4057ee0e00126a2` | 23076 |
| 78000 | 78000000000 | 922381206 | none | `2231450c78017c9ff4057ee0e00126a2` | 23482 |
| 80000 | 80000000000 | 936555046 | none | `2231450c78017c9ff4057ee0e00126a2` | 16320 |
| 82000 | 82000000000 | 953312057 | none | `2231450c78017c9ff4057ee0e00126a2` | 4261 |
| 84000 | 84000000000 | 966086471 | none | `2231450c78017c9ff4057ee0e00126a2` | 22366 |
| 86000 | 86000000000 | 1005255667 | none | `2231450c78017c9ff4057ee0e00126a2` | 20805 |
| 88000 | 88000000000 | 1044734137 | none | `2231450c78017c9ff4057ee0e00126a2` | 21393 |
| 90000 | 90000000000 | 1083858513 | none | `2231450c78017c9ff4057ee0e00126a2` | 22430 |
| 92000 | 92000000000 | 1122928623 | none | `2231450c78017c9ff4057ee0e00126a2` | 22206 |
| 94000 | 94000000400 | 1146718393 | none | `2231450c78017c9ff4057ee0e00126a2` | 21761 |
| 96000 | 96000000250 | 1163305654 | none | `2231450c78017c9ff4057ee0e00126a2` | 4269 |
| 98000 | 98000000550 | 1169598803 | none | `2231450c78017c9ff4057ee0e00126a2` | 16515 |
| 100000 | 100000000000 | 1207161317 | none | `2231450c78017c9ff4057ee0e00126a2` | 22010 |
| 108000 | 108000000500 | 1292246244 | `0df80cf872eb827630782d344fa8a2e2` | `2231450c78017c9ff4057ee0e00126a2` | 22176 |
| 112000 | 112000000000 | 1330107202 | none | `2231450c78017c9ff4057ee0e00126a2` | 22741 |
| 114000 | 114000000500 | 1345752195 | `4d26eb35a97019c3c964012629402fab` | `2231450c78017c9ff4057ee0e00126a2` | 5570 |
| 116000 | 116000000050 | 1351904646 | none | `2231450c78017c9ff4057ee0e00126a2` | 24057 |
| title+1000 | 119920000000 | 1392513207 | `00f059c71df9c98ec5938d87a2f1da94` | `2231450c78017c9ff4057ee0e00126a2` | 5715 |
| name+1000 | 121550000000 | 1423710358 | `93ab752d2dbc12b024a4f9bd5f8cafae` | `2231450c78017c9ff4057ee0e00126a2` | 5490 |
| name+3000 | 123550000950 | 1438901324 | `d9ddda149a4f1472297405c02931ce81` | `2231450c78017c9ff4057ee0e00126a2` | 5244 |
| name+8000 | 128550000100 | 1519461507 | `5e25e4ae2287288b9d817edf7d58c189` | `2231450c78017c9ff4057ee0e00126a2` | 23588 |
| name+13000 | 133550000000 | 1613938348 | `5e25e4ae2287288b9d817edf7d58c189` | `2231450c78017c9ff4057ee0e00126a2` | 23639 |
| name+18000 | 138550000000 | 1704487201 | `9b2ed13e191f5f854227b3d49fcd18dc` | `2231450c78017c9ff4057ee0e00126a2` | 22085 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 118920000000 | 1373202527 | 2839 |
| name | wait_frame | 120550000000 | 1404474977 | 520 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| title | wait_frame | 118920000000 | 1373173359 | 2839 |
| name | wait_frame | 120550000000 | 1404445809 | 520 |
