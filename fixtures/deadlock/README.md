# Deadlock: Planetary Conquest

## Release and setup

The 1996 release on one CD (Accolade), version 1.20 by its README.TXT, as
installed. `files.json` gives the XXH3-128 of the game's files on the hard
disk and of the CD's image.

- `--arg installed=DIR` is the hard disk, with the game in
  `ACCOLADE/DEADLOCK` and the BWCC32.DLL that its setup installs in
  `WINDOWS/SYSTEM`. It is C: in the machine, with an overlay.
- `--arg disc=ISO` is the CD's image, in drive D:.

The scene uses `color256.conf`: the built-in Windows 98 SE on a desktop of
640x480 and 256 colors, a Pentium and 32 MB. 60000 cycles, from 1996-06-01
12:00:00. The named answers are the running program and the instruction
count, and each stop saves the sound's peak.

## Scene: quick-start

    python fixtures/run.py fixtures/deadlock/quick-start.plan.json \
        --setup color256 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=ISO

- **What it runs:** a click and Escape skip the title's films. Quick Start
  shows the race picture, the planet's scan and the landing map with the
  figure beside it, and then the colony. Two ends of turn follow, each
  with the dialog of the turn's events and its portrait.
- **Waits:** for the menu, one frame of the race's film, the landing map
  once the figure stands still, and the colony at each turn, with its
  money and turn number. The dialogs' pictures can't be waited for, as
  their text is picked at random, so those stops come 15 s after the
  colony's wait. A click that misses a dialog ends the run at the next
  colony's wait.
- **What it reaches:** palettes of dialogs that are realized behind the one
  in front, one of them with the handle of a deleted palette (#5453).
  Without that, the race picture, the landing map and the first portrait
  have 16 colors. It doesn't call SetSystemPaletteUse.
- **Limits:** three turns, in which nothing is built.
- **Results** (`compare.py --table`), the same of builds of df3412aff and
  c6599028a. A build of 9f6981052 met the same waits.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 31000 | 31000000000 | 1791692454 | `d6131d014e3239491fe7ec8a87a0a9f8` | `3a5dbd7f1c5317f99cb4768370cdd252` | 32768 |
| 38000 | 38000000000 | 2211159808 | none | `f57e0080e03ae7411ac8bc7e9f97ad54` | 7168 |
| menu+500 | 38580000016 | 2212409807 | `e1791144b05c1d6910c22faa9fdce17f` | `c45d48bd9879d6b1732306338fa4e75c` | 9696 |
| race+500 | 40040000016 | 2216056507 | `b45f4a4a395eee96c9fbc461270b0f77` | `04f000a5366fc1c68a6c58c8bf198ac9` | 9090 |
| landing+500 | 62920000016 | 3005853640 | `703b5ac5f9c30080b5a64a337101fb84` | `0fe073d2b919c9be225750cf0e44b08c` | 0 |
| colony+500 | 65100000000 | 3082177694 | `2d864e0493c9d4aad5fdf875dcc9000e` | `2a012a5f0cfc2aed81aa6f90394c2d35` | 3636 |
| colony+15000 | 79600000016 | 3121002447 | `885cc4c219fd726f75bda4ccb5e58129` | `246d33208c0eb0134d468c0fce657712` | 30451 |
| colony2+500 | 80410000000 | 3162570919 | `e354856821cfa86830f311f0202da55e` | `b3fed6422d66370f3d424a6aa1ad4a0f` | 12120 |
| colony2+15000 | 94910000016 | 3198342342 | `9ae9a144e45e8d5abc4c9907f6b74303` | `5052b5124be8691ca10618434608b37d` | 31227 |
| colony3+500 | 95720000000 | 3239688483 | `103c28726b114a37ac72597bc09af806` | `a379155c80af7c4447077dad9e4bc0d2` | 8484 |
| colony3+15000 | 110220000016 | 3276324770 | `dff212f216b55ce2e7bbf2abaa2b65ab` | `1596a95e94e43b0b43e024b5b8848227` | 31251 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 38080000016 | 2212133796 | 0 |
| race | wait_frame | 39540000016 | 2215439917 | 850 |
| landing | wait_frame | 62420000016 | 3004417005 | 22270 |
| colony | wait_frame | 64600000000 | 3052402637 | 1569 |
| colony2 | wait_frame | 79910000000 | 3132866143 | 199 |
| colony3 | wait_frame | 95220000000 | 3209984845 | 199 |
