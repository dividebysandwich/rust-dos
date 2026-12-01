# Jorune: Alien Logic (CD)

## Release and setup

The release is the CD-ROM edition, version 1.00 going by the game's
`README.TXT`. No patch is known. `files.json` has the XXH3-128 of the
program, its install records, its film and sound files, the two
`*12.GAM` files the install ships (which a new game may start from),
the disc's CUE sheet and all six of its tracks.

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
- **Setup:** `svga.conf`, which sets the machine that `--no-config`
  gives (`svga`, a 486, 16 MB, an SB16 and a GUS), so a change of the
  defaults doesn't change the scene. The installed drive is C: with an
  overlay and the disc is D:. 150000 cycles, from 1995-06-01 12:00:00.
  The named answers have the processor and the memory at every stop.
- **What it reaches:**
  - VESA mode 101h (640x480, 256 colours) through the A0000h bank
    window, with no linear frame buffer: `video.vbe.mode` is `101` and
    `video.vbe.lfb` false at every stop. `/api/stats`
    `dynrec.calls.dev`, the translated code's reads and writes of
    memory that isn't plain RAM, the window among them, goes from
    9,241,448 at 25 s to 37,086,488 at 95 s.
  - DOS/4GW's reflection of the game's bank switches (INT 10h AX=4F05)
    from protected mode to real mode, through the emulator's DPMI host
    (#1275). The recompiler leaves every IRETD and INT, and far JMP in
    protected mode, to the interpreter. `dynrec.calls.fallback_top`
    counts these fallbacks by instruction, in every mode and from every
    caller, interrupt handlers included: from 25 to 95 s, `Iretd` goes
    from 2,461,416 to 5,395,111, `Int` from 885,027 to 2,048,249 and
    `Jmp` from 192,192 to 772,267. #1275's profile of the first room, a
    later scene, puts most of them on the bank switches' path. This run
    doesn't split them by path.
  - CD music through MSCDEX. The log has two `[MSCDEX] Play audio`
    lines: track 3 for the title and menu (`audio.cd` at 11 and 17 s),
    and track 6 for the film from 25 s on.
- **Limits:**
  - `compare.py` doesn't compare logs, so count the `[MSCDEX] Play
    audio` lines in both runs.
  - The audio peak shows that there was sound and no more. It is the
    CD music mixed with whatever the GUS plays, and equal peaks don't
    show that either is the same.
  - The counts are totals from power-on. The run is a slide show of the
    film: pictures at 25 and 35 s, and at 65 and 75 s, are the same.
  - The game's play (the rooms and the city map) isn't reached: the
    opening dialogue takes some 80 clicks.

### Results

Build: main at f4c8e5f1, going by the commit that is built into the
program. The `cargo -v` log saved with the build shows all 22 of the
workspace's packages compiled from one checkout, none `Fresh`, and
`src/lib.rs` and `src/main.rs` compiled. Two runs gave the same results
(`compare.py --repeat`), with the runner at f4c8e5f1.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 5000 | 5000000003 | 679930032 | `5b71acb4c65070f4303d7bedb6dca609` | `7cbed8fc94b8518e9bdadaf08f6cc433` | 0 |
| 11000 | 11000000003 | 1507500652 | `3dc74249771976d090704beb7a1975e6` | `78f705c971ff0a7ba7d304bc9d20c926` | 2215 |
| 17000 | 17000000003 | 2330448751 | `d7111845d655b8cd9aa191230b263a23` | `eff7214fcb50fd7b61c06cdbf010db5d` | 6585 |
| 25000 | 25000000003 | 3433257177 | `5e0ea8227933e19b9f013f24f826acb5` | `9a9fb55fd863a6846bab57fc931bfe2f` | 4264 |
| 35000 | 35000000003 | 4813624793 | `5e0ea8227933e19b9f013f24f826acb5` | `eba197cba20dc9a9055ca8f02513564d` | 3391 |
| 45000 | 45000000003 | 6193432456 | `201f65d76b0b60e69fc48262eeb6b678` | `c1b571e5d4c619cfe78edc5500f7f21f` | 4844 |
| 55000 | 55000000003 | 7573094358 | `38dbd1cdd006a2065b2f9d50744b2ef4` | `4879a95ff657c073ad4e7e45ed4bc2b4` | 3189 |
| 65000 | 65000000003 | 8953011753 | `9ab15e170eeb18235947b7d8ee124122` | `0901942ca85b3359e9b74cf40f7041de` | 5642 |
| 75000 | 75000000003 | 10333458217 | `9ab15e170eeb18235947b7d8ee124122` | `60c87ba2bb3512765ebb9f451033fc11` | 4335 |
| 85000 | 85000000003 | 11713312097 | `b62c4111083a6ee24695790c3449192b` | `7196fa6274f6fd91c9623a3d546796f0` | 9217 |
| 95000 | 95000000716 | 13093208483 | `58f6f7de7175b8b233a24677cd26337e` | `c2033f2d8ee0842155709055937e4c58` | 7773 |
