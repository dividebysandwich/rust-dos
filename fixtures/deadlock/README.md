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
- **The race dialog:** the radio buttons for the races stand in plain gray
  boxes on the marble. Windows 98 SE in 86Box shows the same. The game is
  marked for Windows 3.10, and Windows then asks for the colors of every
  button with `WM_CTLCOLORBTN`, as the built-in one does since #5711.
- **Results** (`compare.py --table`) of main at 406af278a.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 31000 | 31000000000 | 1791692454 | `d6131d014e3239491fe7ec8a87a0a9f8` | `3a5dbd7f1c5317f99cb4768370cdd252` | 32768 |
| 38000 | 38000000000 | 2211159808 | none | `f57e0080e03ae7411ac8bc7e9f97ad54` | 7168 |
| menu+500 | 38580000016 | 2212409807 | `e1791144b05c1d6910c22faa9fdce17f` | `c45d48bd9879d6b1732306338fa4e75c` | 9696 |
| race+500 | 40040000016 | 2216055798 | `0452080c1fd11ecfb7a4210296b7e247` | `299ea3af8bb86a3278160d6fff47204c` | 9090 |
| landing+500 | 62900000016 | 3005818714 | `703b5ac5f9c30080b5a64a337101fb84` | `df63a761d6b2d2dd4372eec92ad46205` | 0 |
| colony+500 | 65080000000 | 3082305952 | `2d864e0493c9d4aad5fdf875dcc9000e` | `0e127cdd003031b4d0ec340315572da2` | 3636 |
| colony+15000 | 79580000016 | 3121131491 | `885cc4c219fd726f75bda4ccb5e58129` | `598810ed78e2a4d399182ddafcd23f33` | 30612 |
| colony2+500 | 80390000000 | 3162699920 | `e354856821cfa86830f311f0202da55e` | `ead7af2341fcebc4eec43fd6863b68c5` | 12120 |
| colony2+15000 | 94890000016 | 3198471447 | `9ae9a144e45e8d5abc4c9907f6b74303` | `c1b5fe6e23d124d45821748551883662` | 31312 |
| colony3+500 | 95700000000 | 3239817647 | `103c28726b114a37ac72597bc09af806` | `abc3a2d4de8976431aae8c4d2db6c024` | 8484 |
| colony3+15000 | 110200000016 | 3276454254 | `dff212f216b55ce2e7bbf2abaa2b65ab` | `9a66daf1824376da3476d1550257aa93` | 31242 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 38080000016 | 2212133796 | 0 |
| race | wait_frame | 39540000016 | 2215439207 | 850 |
| landing | wait_frame | 62400000016 | 3004382060 | 22250 |
| colony | wait_frame | 64580000000 | 3052532046 | 1569 |
| colony2 | wait_frame | 79890000000 | 3132995144 | 199 |
| colony3 | wait_frame | 95200000000 | 3210114009 | 199 |
