# Aliens: A Comic Book Adventure (1995)

## Release and setup

The CD release by Cryo and Mindscape, two discs, version 1.01 going by the
game's menu. The game was installed to C: in rust-dos, with the default
machine, by the first disc's own `D:\ALIENS\INSTALL.BAT` (`I.EXE`, then
`SETUP.EXE`), which puts `C:\ALIENS\` and `C:\ALIENS.CFG` there. That file,
as SETUP wrote it, names a Sound Blaster 16 at 220h, IRQ 7, DMA 5, and a
Roland Sound Canvas at 330h for the music. The game itself runs from the CD
(`D:\ALIENS\ALIENS.EXE`) and reads `C:\ALIENS.CFG` at its start.

`files.json` has the XXH3-128 of `ALIENS.CFG` and of the first disc's CUE
sheet and image. Its scene uses only the first disc.

- `--arg game=DIR` is the installed drive C: (the folder that holds
  `ALIENS.CFG` and `ALIENS\`). The run puts an overlay on it.
- `--arg disc1=FILE` is the first disc's CUE sheet, which is D:.

## Scene: second-run

    python fixtures/run.py \
        fixtures/aliens-a-comic-book-adventure/second-run.plan.json \
        --setup sb16 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE

- **What it runs:** `ALIENS.EXE` from the CD, twice, the first time from
  `[autoexec]`. Esc at 8, 11 and 14 s skips the intro. At 40 s a click on
  LOAD ADVENTURE, at 44 s one on its QUIT and at 48 s one on the menu's QUIT
  end the first run. At 56 s `ALIENS` is typed at the prompt, Esc at 64, 67
  and 70 s skips the intro again, and at 98 s LOAD ADVENTURE is clicked.
  Each click is a move, a press 200 ms later and a release 150 ms after
  that.
- **Setup:** `sb16.conf`: the default machine (486, 16 MB, SVGA, SB16 and
  GUS), 100000 cycles, from 1995-04-11 12:34:56. The picture comes from the
  VGA, checked at every stop.
- **What it reaches:** the INT 33h driver calling the game's event handler
  through IRQ 12 while the game runs in protected mode, then the shell's
  load after the game ends, and the same game started again. The game's
  extender sets up protected mode itself, through VCPI, so the built-in DPMI
  host can't pass the call down to real mode for it. The named answers are
  `program`, `shell_idle`, `pic.imr`, `pic.irr`, `mouse.event_handler` and
  `video.name` of `/api/status`. The picture at 102 s shows whether the
  second run took the click: the load screen if it did, the menu if not.
- **Limits:** no adventure is started or loaded, and the scene doesn't reach
  the second disc.

### Results

Build: the branch of #2632 at 5a5644e6, going by the commit that is built
into the program. The log saved with the build shows all 22 of the
workspace's packages compiled from one checkout, and none reused. The
pictures show the intro at 8 s, the menu at 40, 48 and 98 s, the load screen
at 44 and 102 s, and the prompt at 56 s. The two pictures of the load screen
differ only in the Q of its QUIT, white at 44 s and yellow at 102 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000000 | 382030086 | `5683a6b4f531a918819ed7a1c2125e4a` | `dbfe71c05221caa49f1c633596d69a1a` |
| 11000 | 11000000000 | 678081532 | none | `dbfe71c05221caa49f1c633596d69a1a` |
| 14000 | 14000000000 | 973577567 | none | `dbfe71c05221caa49f1c633596d69a1a` |
| 40000 | 40000000000 | 2802052542 | `2983d61efb27f48a8c07731dd9388ad1` | `dbfe71c05221caa49f1c633596d69a1a` |
| 44000 | 44000000840 | 2827432940 | `aafe8ca857bf5a1b87b74f065c06090d` | `032eab76fa3df068c487fc1c02bd2fbe` |
| 48000 | 48000000540 | 3012290840 | `2983d61efb27f48a8c07731dd9388ad1` | `032eab76fa3df068c487fc1c02bd2fbe` |
| 56000 | 56000000010 | 3018257773 | `e8954b2983f03795b41cb20907f75fc7` | `1aeff1810b0825e152aa3584ed141d9a` |
| 64000 | 64000000000 | 3376179990 | none | `dbfe71c05221caa49f1c633596d69a1a` |
| 67000 | 67000000000 | 3672222853 | none | `dbfe71c05221caa49f1c633596d69a1a` |
| 70000 | 70000000000 | 3968449982 | none | `dbfe71c05221caa49f1c633596d69a1a` |
| 98000 | 98000000190 | 5825643555 | `2983d61efb27f48a8c07731dd9388ad1` | `dbfe71c05221caa49f1c633596d69a1a` |
| 102000 | 102000000750 | 5851055143 | `ee94d9669d9cb8a370e84b8163564d4e` | `032eab76fa3df068c487fc1c02bd2fbe` |

Main at f4c8e5f1 gives the same times, instruction counts, pictures and
answers up to 98 s. At 102 s its second run hasn't taken the click: the
picture is the menu's, and IRQ 12 is requested and masked (`pic.irr`
`["00","10"]`, `pic.imr` `["00","FF"]`). Its row:

| 102000 | 102000000900 | 5837877409 | `2983d61efb27f48a8c07731dd9388ad1` | `485512db00b16e4cd55462b46987460d` |
