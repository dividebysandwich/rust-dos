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

Results of b939a63e (#2894, video memory at the card's bus speed) on
Windows. The named answers are the same as above at every stop: the
same program at each, and the demo ended with code 0 by 232 s. The
pictures differ where the demo's parts are at other frames, since each
frame's copy to video memory now takes the VLB's time, and the end
picture at 220 s and 232 s is the same. The same emulated time holds up
to 12% fewer instructions.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 10000 | 10000000230 | 165033686 | `1227229a17601ae675cf5fc164f4f1ab` | `5d07c815378a093e9421664849daf8e7` | 32767 |
| 38000 | 38000000030 | 457837705 | `a6989070fc9b1ee50bc808b284fb4443` | `5d07c815378a093e9421664849daf8e7` | 32767 |
| 48000 | 48000000030 | 616028577 | `b66193e1373729efebf232011daa0aab` | `aab8972bfd5de1f3d6ba828ddadc397e` | 32767 |
| 75000 | 75000000030 | 1054846100 | `a1952ee1da4a6b48c3d5bcf353782b58` | `2540de3950c2a77bc405aded0bf8b43d` | 29917 |
| 100000 | 100000000190 | 1384561506 | `36839fd1db922a1bf9d2010eb6c37ae1` | `2540de3950c2a77bc405aded0bf8b43d` | 32767 |
| 130000 | 130000000030 | 1866617087 | `abc66326863fd03f5ba5e99b67135296` | `2540de3950c2a77bc405aded0bf8b43d` | 32767 |
| 160000 | 160000000030 | 2254093205 | `2f7e63a8ad9de3a9e3a440364398d532` | `2540de3950c2a77bc405aded0bf8b43d` | 32767 |
| 190000 | 190000001030 | 2564713102 | `8d1c349401c681682edc78759f3c5ce1` | `8a57a50fe2552c8594e785b63c7ff9e0` | 32767 |
| 220000 | 220000000950 | 2889978190 | `a8f83e5f1ec75c7c0db2490313c5f582` | `876c17fda88f05c74304ccf66f688ed0` | 32767 |
| 232000 | 232000000070 | 2901998352 | `648221fd8fee1f02ae81cf16f81b7339` | `1692da1d1949142ba06b2ac6c6754568` | 8914 |

## Probe: the morph fade (`probe-fadeprb/`)

`fadeprb.asm` is a resident probe of ours for the fade after the
morphing object (#2879). It takes the RTC's periodic interrupt at
1024 Hz and sorts each sample by the demo's code it stopped in: the
fade's loop, its retrace wait and palette write, and the frame
routine's drawing, retrace wait, 64,000-byte copy to video memory and
clear. It records a line for each pass of the fade: the steps left and
the counter the fade read. Run a second time, it writes them to
`FADE.BIN`, which `parse.py FADE.BIN` prints. It finds the demo's code
by a hash of 10 of its bytes, and changes none of the demo's files.
Build it with OpenWatcom: `wasm fadeprb.asm`, then `wlink format dos
com file fadeprb.obj`.

To run it, put `FADEPRB.COM` beside `ACME-BUG.EXE` on C: and start the
machine of `dos.conf` with this `[autoexec]`, `--deterministic`, a fixed
`--cycles` and `--start-time 1994-12-28 12:00:00`. The fade comes at
about 90 s, and the second `FADEPRB` writes the file once the demo has
ended, at about 170 s at 52,800 cycles; 300 s is enough:

    CLS
    C:
    FADEPRB
    ACME-BUG
    FADEPRB

Per pass of the fade, at 52,800 cycles (averages in ms over the passes
between the first and the last; 86Box's from #2879):

| Build | Counter reads | Passes | Fade's length | Frame's drawing | Copy to video memory |
|---|---|---|---|---|---|
| 86Box 6.0, 486DX2-66, GD5428 on the VLB | 1 or 2 | 9 | 0.34 s | 27.0 | 9.0 |
| main at 4fb6dfc2 | 1, and 0 three times | 19 | 12.2 s | 10.1 | none counted |
| 509a7b2d (#2894) | 1, and 2 twice | 14 | 0.37 s | 10.7 | 7.9 |

On main the copy takes 0.3 ms, the reads that find no tick of the
counter make the fade wait 3.9 s each, and the fade takes 12.2 s. With
the copy at the card's bus speed (#2885), each pass takes two refreshes
and every read finds a tick, as in 86Box. The drawing still takes less
than half of 86Box's time: rust-dos charges an instruction alike
whatever it is (#2879).
