# Star Trek: Generations (1997)

## Release and setup

MicroProse's release of 1997 on two CDs, installed with the first
disc's setup on the built-in Windows 98 SE as a Maximum install, with
DirectX 3.0a, to `C:\Program Files\Generations`. `files.json` has the
XXH3-128 of `sgens.exe`, `sgens.ini`, the install's `REGISTRY.REG` and
both discs.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Program Files` and `REGISTRY.REG`. It is C: in the machine, with an
  overlay.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the CUE sheets of the
  two CDs, which are D:, the first in from power-on.

`voodoo3.conf` is the built-in Windows 98 SE, a Voodoo3 drawn in
software (checked at every stop), `pentium_ii`, 128 MB, 150000 cycles,
from 1997-12-01 12:00:00. Its `[autoexec]` ends in the game's folder.

## Scene: intro-films

    python fixtures/run.py fixtures/star-trek-generations/intro-films.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** the plan types `SGENS` at 8 s and gives no other
  input. Stops every 4 s from 20 to 88 s.
- **What it reaches:** the intro films, 640x320 Cinepak that the game
  decodes by calling ICDecompress itself (#3771), in 640x480.
- **Limits:** the input is at a fixed time, with no waits.

### Results

Builds: main at 793ce5405 and the branch of #3771's fix. One run each,
from power-on.

- Main logs 1070 Cinepak frames cut short ("cut short" in the log), and
  at 44 s the lower part of the frame is left black. The pictures of 14
  of the 19 stops differ from the branch's, each of them in the films.
- The branch logs none, and draws whole frames at every stop.
- At 88 s both show the top strip of one shot over the next shot below,
  at a cut between two shots. Stops every 250 ms from 86 to 92 s, on the
  branch, show it only at 88 s: the next stop has the new shot whole.
