# Bilingual Adventure

## Release and setup

The SAM76 port of Colossal Cave Adventure, in English and French: the
interpreter `S76M.EXE` (dated 1992-09-21) with the scripts `AD76.SAM`
and `ADSTAR.SAM` and their data files. The release has no version
number. `files.json` has the XXH3-128 of the interpreter, `AD.BAT`, the
two scripts, and the English and French text files the scene reads.

- `--arg game=DIR` is the folder with the release's files, unpacked as
  they come, which is C:. Nothing is installed.

## Scene: title

    python fixtures/run.py fixtures/bilingual-adventure/title.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `AD.BAT` from `[autoexec]`, which runs
  `S76M AD76`. The interpreter sets the CGA's 640x200 mode (INT 10h
  AX=0006h), draws an outline map with INT 10h AH=0Ch, and writes the
  title text to the right of it with INT 21h AH=40h to handle 1, after
  moving the cursor with INT 10h AH=02h. The title is whole by 5 s
  (`title-5s`) and still there at 15 s (`title`). The plan then types
  `e` for English, and the game switches to the 80x25 text mode and
  asks for the page width (`width`). It types `80` (`welcome`) and
  `onwards`, and the scene ends at the first room (`road`).
- **Setup:** `svga.conf`, which sets the machine that `--no-config`
  gives (`svga`, a 486, 16 MB), so a change of the defaults doesn't
  change the scene. C: has an overlay. 20000 cycles, from 1992-09-08
  12:00:00. The answers have the program and the video mode at every
  stop.
- **What it reaches:** DOS's console output in a graphics mode, the
  title's text (#2790), and in the 80x25 text mode after it.
- **Limits:** the stops are at fixed times, with waits for the game's
  text after the title. The title's stops come before any input, so a
  change of the loading time moves them only if the title isn't whole
  by 5 s.

## Scene: quit

    python fixtures/run.py fixtures/bilingual-adventure/quit.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** the title scene's stops, and at `road` it types
  `quit`. The game prints the score and ends, and `AD.BAT` ends after
  it. The last stop (`prompt`) is 2 s after the game's goodbye ("That's
  fair but you could do a lot better."), at the prompt.
- **Setup:** as the title scene's.
- **What it reaches:** the end of a batch file after a program that ran
  COMMAND /C: the interpreter runs `COMMAND.COM /C C:` as it starts
  (#2819). MS-DOS 6.22 shows an empty line between the empty prompt
  that ends `AD.BAT` and the prompt after it.
- **Limits:** as the title scene's. The `prompt` stop comes at a fixed
  time after the goodbye.

## Results: title

The pictures' XXH3-128, by build. Both builds meet the waits at the same
emulated times and instruction counts, and the answers are the same.

| Stop | main 19076c3d5e75 | branch of #2791, 14a6c0383869 |
|---|---|---|
| `title-5s`, `title` | `f728a627e89bb9cb1a088978086fdb12` | `0955c388dd68e627152a9cbd922d9635` |
| `width` | `55d7f5a9224389e0fd6ae359f0bfa311` | the same |
| `welcome` | `f0094010aae904965d24150ec9fec955` | the same |
| `road` | `e1a22dddcc0fa180b27a93fa9d84a300` | the same |

On main each line of the title is one row of dots across the map. On the
branch the title's five lines are readable, in green, to the right of
the map, from column 44.

## Results: quit

The pictures' XXH3-128, by build. Both builds meet the waits at the same
emulated times and instruction counts, and the answers are the same.

| Stop | main 32519d4608a9 | branch of #2840, 52e303f25f5d |
|---|---|---|
| `title-5s`, `title` | `0955c388dd68e627152a9cbd922d9635` | the same |
| `width` | `55d7f5a9224389e0fd6ae359f0bfa311` | the same |
| `welcome` | `f0094010aae904965d24150ec9fec955` | the same |
| `road` | `e1a22dddcc0fa180b27a93fa9d84a300` | the same |
| `prompt` | `618ea8868ebd3eaf60635d4d987ad3f4` | `4f739b8c9054dd5244ef942253fd1081` |

On main the prompt after `AD.BAT` follows its empty prompt on the next
line. On the branch an empty line comes between them, as on MS-DOS 6.22.
