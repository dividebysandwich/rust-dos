# Space Empires II (1995)

Malfador Machinations' shareware version 1.5 for Windows 3.1, a Visual
Basic 3 program: the files of its archive, copied to a folder.

## Setup

- `--arg game=DIR` is that folder, with `SPACEMP2.EXE` in it. It is C:
  in the machine, with an overlay, so a run changes nothing in it.

`files.json` checks the game's program and libraries. The scene uses
`win16.conf`: the built-in Windows 98 SE on an 800x600 desktop,
`machine=svga_s3`, `cpu=pentium`, 32 MB. 60000 cycles, from 1995-10-01
12:34:56.

## Scene: new-game

    python fixtures/run.py fixtures/space-empires-2/new-game.plan.json \
        --setup win16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `SPACEMP2.EXE`, from `[autoexec]`. OK on the
  shareware notice at 14 s. One computer player, a small galaxy and the
  name Terra at 20 s, New Game at 24 s, OK at 36 s, and Create Design in
  the Empire menu at 44 s.
- **What it shows:** the title's stars at 3 s, its battle at 6 s, the
  notice at 14 s, the players' window at 20 and 24 s, the message to the
  first player at 36 s, the first turn's map at 44 s and the design window
  at 49 s.
- **What it reaches:** WIN87EM's `__fpMath` for each `Int` of the program,
  and the 16-bit `SubtractRect`, which the scroll bar control of its list
  calls. Without the first, the game stops with "Illegal function call"
  as it draws its stars. Without the second, it ends after the title.

## Results

On Windows with `1d9d6227ca40c281bd188b9104cc3ecc3e569111`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 3000 | 3000000000 | 165922964 | `b1e0fa9955148b4da3d8d23b819cbd6c` | `97e81c130ae1a5c9ab04fac1577def93` |
| 6000 | 6000000000 | 342705150 | `06ecf4ba4ee894ed2faf937ae4937d3d` | `97e81c130ae1a5c9ab04fac1577def93` |
| 14000 | 14000000016 | 531916417 | `48525c11e4dbce3a4070f4d87bbb9a28` | `97e81c130ae1a5c9ab04fac1577def93` |
| 20000 | 20000000016 | 533166941 | `78af803365df2d9cc99ded67de6904c2` | `97e81c130ae1a5c9ab04fac1577def93` |
| 24000 | 24000000016 | 542268429 | `671e99047ffc4bec7a006b7ff0568487` | `97e81c130ae1a5c9ab04fac1577def93` |
| 36000 | 36000000016 | 550401261 | `9d767ee0a437ca86e9321d129b82626f` | `97e81c130ae1a5c9ab04fac1577def93` |
| 44000 | 44000000016 | 551565312 | `ff9fbe37e105efbd60763761243430dd` | `97e81c130ae1a5c9ab04fac1577def93` |
| 49000 | 49000000016 | 553089118 | `2922639825ffa93716fc771a7b0dc443` | `97e81c130ae1a5c9ab04fac1577def93` |
