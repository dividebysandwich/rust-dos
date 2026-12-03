# Bugfixed (ACME, 1994)

## Release and setup

The demo ACME showed at The Party IV in December 1994, as released
there: one program, `ACME-BUG.EXE`, which holds every part in its own
library. Its XXH3-128 is in `files.json`. The demo's NFO asks for a 386
or better, and names a Pentium and a Gravis Ultrasound as the best.

- `--arg demo=DIR` is C:, under an overlay: a folder with
  `ACME-BUG.EXE`, as the release's archive unpacks it.

## Scene: demo

    python fixtures/run.py fixtures/bugfixed/demo.plan.json \
        --setup dos --exe RUST-DOS --work WORK --name NAME \
        --arg demo=DIR

- **What it runs:** `ACME-BUG.EXE` from `[autoexec]`, with no input, to
  its end and back at the prompt. Its loader makes a PSP with INT 21h
  AH=55h for the program it runs first and sets the PSP's terminate
  address to its own code. That program has the loader run each part
  of the demo in the same way, and each part's end goes back to the
  loader through that address with the first program's PSP current
  (#2787).
- **Setup:** `dos.conf`, the machine that `--no-config` gives (`svga`,
  a 486, 16 MB, an SB16 and a GUS), so a change of the defaults doesn't
  change the scene. The demo plays its music on the GUS. 25000 cycles,
  at which every frame of the morphing object's fade takes a timer
  tick, from 1994-12-28 12:00:00.
- **What it reaches:** the text intro (10 s), the glenzcube (38 s), and
  the parts after it, which build without input: the globe, a morphing
  object, pictures, a torus, a Mandelbrot zoom, a landscape, a
  scroller, a tiled zoomer and the end picture. The named answers have
  `program`, `current_psp` and `last_exit` at every stop: from 48 s the
  demo is still running, and at 232 s it has ended with code 0 and the
  machine is at the prompt.
- **Limits:** a fixed speed, so the scene doesn't show what
  `cycles=auto` does. The fade at the end of the morphing object steps
  by the timer ticks each frame took, and a frame that took none makes
  it run for seconds without drawing, which happens at the speeds
  `cycles=auto` gives the demo's 3D parts (#2836). `audio.peak` shows
  that there was sound, and no more.

Results of 42a4fca8 (the fix of #2787) on Windows:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000750 | 165797097 | `b5dd2544dd638f950d981f1a06857be1` | `5d07c815378a093e9421664849daf8e7` | 32767 |
| 38000 | 38000000030 | 535111986 | `b51b087f1ca236b709552a38df2ed574` | `5d07c815378a093e9421664849daf8e7` | 32767 |
| 48000 | 48000000030 | 697965086 | `bf317aa0e15d8ed1028a33e3c7cb8008` | `aab8972bfd5de1f3d6ba828ddadc397e` | 32767 |
| 75000 | 75000000030 | 1148455908 | `a1952ee1da4a6b48c3d5bcf353782b58` | `2540de3950c2a77bc405aded0bf8b43d` | 29077 |
| 100000 | 100000000950 | 1574921305 | `c1ddef693a4d452e9e8eaca28eb702f1` | `2540de3950c2a77bc405aded0bf8b43d` | 32767 |
| 130000 | 130000000030 | 2083268377 | `329f119363cd5fbd13ded743b0258c3a` | `2540de3950c2a77bc405aded0bf8b43d` | 32767 |
| 160000 | 160000000030 | 2577078896 | `e9686ed0a07cbc23f4715fb9ef05a768` | `2540de3950c2a77bc405aded0bf8b43d` | 32767 |
| 190000 | 190000000190 | 2964370582 | `289a70712a1dfb53b6b1739f77d8cb03` | `8a57a50fe2552c8594e785b63c7ff9e0` | 32767 |
| 220000 | 220000000030 | 3301840657 | `a8f83e5f1ec75c7c0db2490313c5f582` | `876c17fda88f05c74304ccf66f688ed0` | 32767 |
| 232000 | 232000000070 | 3313905532 | `648221fd8fee1f02ae81cf16f81b7339` | `1692da1d1949142ba06b2ac6c6754568` | 8880 |

Main at 32519d46 gives the same first two stops. From 48 s on it is at
the prompt, after the glenzcube part's end went to the shell.
