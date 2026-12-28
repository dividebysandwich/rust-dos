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

- **What it runs:** a click ends the title's film. Quick Start shows the
  race picture, the planet's scan and the landing map, and then the
  colony. Two ends of turn follow, each with the portrait of the turn's
  events.
- **What it reaches:** palettes of dialogs that are realized behind the one
  in front, one of them with the handle of a deleted palette (#5453).
  Without that, the race picture, the landing map and the first portrait
  have 16 colors.
- **Limits:** three turns, in which nothing is built.
- **Results** (`compare.py --table`):

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 31000 | 31000000000 | 1794570719 | `d6131d014e3239491fe7ec8a87a0a9f8` | `325376289009faf9fcb24aad29fe85dd` | 32768 |
| 38000 | 38000000000 | 2214038073 | none | `82ba6a821ae93f335f891713c78ec234` | 7168 |
| 47000 | 47000000016 | 2219971233 | `e1791144b05c1d6910c22faa9fdce17f` | `28808ef6166f586afc8d68b3474f0e64` | 25650 |
| 59000 | 59000000016 | 2237452213 | `371e3779aa82508b700f1628edf435b5` | `8c34531eec4100f33926ff5214f161e2` | 19796 |
| 72000 | 72000000000 | 2952905473 | `ac6a645c44d49262577edb3c52c6f846` | `79d0a44b8134b56f72c3e260020e3b2f` | 0 |
| 87000 | 87000000016 | 3043196161 | `703b5ac5f9c30080b5a64a337101fb84` | `42c309d14223ab654e90fae68761329a` | 0 |
| 88500 | 88500000000 | 3049805360 | `91b939067cc0eda7caa33c65e225b283` | `c487b2d42362c1dbd4ace731e940c785` | 0 |
| 99000 | 99000000000 | 3656649377 | `e39a8e1aa936b229d2ab1d086c7f1b2b` | `b29208118c3b5c738e871ccbd6548fa8` | 32212 |
| 113000 | 113000000016 | 3694080623 | `885cc4c219fd726f75bda4ccb5e58129` | `92bb382a2bcfb11913af6573171aa61b` | 31200 |
| 115000 | 115000000000 | 3806090578 | `e354856821cfa86830f311f0202da55e` | `ce1d4af0e9a18d268f0ec25738aa605f` | 13736 |
| 126000 | 126000000016 | 3840753146 | `f3e68ee087b0fb8adf5bf6f10694a8e8` | `a2acc162d32a4546f7be1288b32a6dd6` | 31225 |
| 128000 | 128000000000 | 3952853658 | `103c28726b114a37ac72597bc09af806` | `38119263d1e94756144e3f28eed76df5` | 10706 |
| 138000 | 138000000016 | 3978032412 | `36fed37aa82a5fe164445e5835f6e619` | `f825ce08dfb7efca08b9724fe44f43cc` | 5454 |
