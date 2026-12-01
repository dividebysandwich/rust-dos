# Jorune: Alien Logic (CD)

## Release and setup

The release is the CD-ROM edition, version 1.00 going by the game's
`README.TXT`. No patch is known. `files.json` has the XXH3-128 of the
program, its install records, its film and sound files, the disc's CUE
sheet and all six of its tracks.

- `--arg game=DIR` is the C: drive that the disc's own `INSTALL.EXE`
  installed the game to, run in rust-dos with the "Deluxe" method (all
  files on the hard disk) to `C:\ALIEN`. The installer runs no sound
  setup: the game finds the cards from `BLASTER` and `ULTRASND`. The run
  refuses the folder if the game has saved a game (`GAMES.SAV`,
  `SAVE0.GAM`), since the menu's Load game list would change.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. Track 1 is
  data (`MODE1/2352`), and the other five are audio. The game plays its
  music from them.

## Scene: intro

    python fixtures/run.py fixtures/alien-logic/intro.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `ALIEN.EXE` from `[autoexec]`, under the DOS/4GW
  that is bound into it. The title shows by 11 s and the menu by 17 s.
  At 17 s the plan clicks "Start new game", and the opening film plays
  with no more input to the last stop at 95 s.
- **Setup:** `svga.conf`, the `--no-config` machine (`svga`, a 486,
  16 MB, an SB16 and a GUS), with the installed drive as C: with an
  overlay and the disc as D:. 150000 cycles, from 1995-06-01 12:00:00.
- **What it reaches:**
  - VESA mode 101h (640x480, 256 colours) through the A0000h bank
    window, with no linear frame buffer: `video.vbe.mode` is `101` at
    every stop. `/api/stats` `dynrec.calls.dev`, the translated code's
    reads and writes of memory that isn't plain RAM, the window among
    them, goes from 9,241,448 at 25 s to 37,086,488 at 95 s.
  - DOS/4GW's reflection of the game's bank switches (INT 10h AX=4F05)
    from protected mode to real mode, through the emulator's DPMI host
    (#1275). The recompiler leaves protected-mode IRETD, INT and far
    JMP to the interpreter, and #1275 traces most of them to that path.
    `dynrec.calls.fallback_top` counts them: from 25 to 95 s, `Iretd`
    goes from 2,461,416 to 5,395,111, `Int` from 885,027 to 2,048,249
    and `Jmp` from 192,192 to 772,267.
  - CD music through MSCDEX. The log has two `[MSCDEX] Play audio`
    lines: track 3 for the title and menu (`audio.cd` at 11 and 17 s),
    and track 6 for the film from 25 s on.
- **Limits:**
  - The audio peak shows that there was sound and no more. It is the
    CD music mixed with whatever the GUS plays, and equal peaks don't
    show that either is the same.
  - The counts are totals from power-on. The run is a slide show of the
    film: pictures at 25 and 35 s, and at 65 and 75 s, are the same.
  - The game's play (the rooms and the city map) isn't reached: the
    opening dialogue takes some 80 clicks.

### Results

Build: main at f4c8e5f1, going by the commit that is built into the
program. Two runs gave the same results (`compare.py --repeat`), with
the runner at f4c8e5f1.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000003 | 679930032 | `5b71acb4c65070f4303d7bedb6dca609` | `9e1cfe0d17d308f777b6c4a030a5655e` | 0 |
| 11000 | 11000000003 | 1507500652 | `3dc74249771976d090704beb7a1975e6` | `061f426ba8b0462d72f820ebfdf3102f` | 2215 |
| 17000 | 17000000003 | 2330448751 | `d7111845d655b8cd9aa191230b263a23` | `b5c3a3cd3b958920366e925ad8579349` | 6585 |
| 25000 | 25000000003 | 3433257177 | `5e0ea8227933e19b9f013f24f826acb5` | `35e3e75f382098055968c9d226fe4606` | 4264 |
| 35000 | 35000000003 | 4813624793 | `5e0ea8227933e19b9f013f24f826acb5` | `bb348d90b7f0f9a92e5c86ef12cf699f` | 3391 |
| 45000 | 45000000003 | 6193432456 | `201f65d76b0b60e69fc48262eeb6b678` | `065d54c447514980dd9c3a4e12950be5` | 4844 |
| 55000 | 55000000003 | 7573094358 | `38dbd1cdd006a2065b2f9d50744b2ef4` | `cda9f15df8b96904a62ec8116125dffb` | 3189 |
| 65000 | 65000000003 | 8953011753 | `9ab15e170eeb18235947b7d8ee124122` | `81b215c0a28eb5aa8152a16d2359f666` | 5642 |
| 75000 | 75000000003 | 10333458217 | `9ab15e170eeb18235947b7d8ee124122` | `37db083e9e52fbc05d6067ce654a4610` | 4335 |
| 85000 | 85000000003 | 11713312097 | `b62c4111083a6ee24695790c3449192b` | `1f4cc78e5b37c3f9bac970ec8f308265` | 9217 |
| 95000 | 95000000716 | 13093208483 | `58f6f7de7175b8b233a24677cd26337e` | `3d897761b7e4c76ff59cb3a3fe3fdd8a` | 7773 |
