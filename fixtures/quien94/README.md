# Quien es Cualo (1994): the intro scene

`intro.plan.json` plays INTRO.EXE from power-on: at the
prompt it types `intro`, stops at 12 s on the title screen
(and presses space there), and stops again at 20 s on the
first intro slide. The setup is `intro.conf` (defaults
otherwise: a 486 with 16 MB, as `--no-config` derives),
the game folder is `--arg game=<folder>` on drive C: as an
overlay, and the plan's `--cycles` is 3000.

Replay, with a build of this branch and of main:

```
python3 fixtures/run.py fixtures/quien94/intro.plan.json \
    --setup intro --exe /path/to/rust-dos --work WORK \
    --name quien-branch --arg game=/path/to/Quien94
python3 fixtures/run.py fixtures/quien94/intro.plan.json \
    --setup intro --exe /path/to/main-rust-dos --work WORK \
    --name quien-main --arg game=/path/to/Quien94
python3 fixtures/compare.py WORK/quien-main WORK/quien-branch
```

On main the title stop is the text screen reading
"Illegal function call in module INTRO2 at address
05BA:1C2F" (the frame hash differs from the branch's at
that stop, and `program` is still INTRO.EXE, waiting for
a key). On this branch the title stop is the
"¿QUIEN ES CUALO?" title picture and the slide stop is
the first slide, reached after the space press at the
title stop. The scene reaches the changed code directly:
getting to the title runs the palette setup whose
backwards LODS loop over its colour table, with an
INT 10h AH=10h call per entry, is where main cleared DF
(see the pull request and `fixtures/probe-int10-df/`).
