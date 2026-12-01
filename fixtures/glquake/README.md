# GLQuake 0.95

## Release and setup

The scene runs GLQuake 0.95 on a copy of some of the files of an
installed Quake, without 3dfx's MiniGL (`opengl32.dll`) and nine of the
model files. GLQuake imports `OPENGL32.dll` by its name alone, and the
built-in Windows then loads its own OPENGL32. The copy has to be without
`opengl32.dll`, which `files.json` checks.

    python fixtures/glquake/prep.py INSTALLED NEW

`INSTALLED` is the folder with `Glquake.exe`. `prep.py` checks the
source files against `files.json` before it copies them to the new
folder `NEW`. `--arg game=NEW` is that folder.

The GLQuake 0.95 in the name is what its console shows at 4 s. The
release of the installed Quake isn't checked beyond the hashes of the
files that are copied: they are in `files.json`.

## Scene: timedemo

    python fixtures/run.py fixtures/glquake/timedemo.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=NEW

- **What it runs:** `GLQUAKE.EXE -condebug +gl_finish 0 +timedemo demo1`
  with no input. The stops are every 2 s from 2 to 60 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn with OpenGL (checked at every stop), `pentium_ii`, 128 MB, and
  the copy as C: with an overlay. 100000 cycles, from 1999-06-01
  12:00:00.
- **What it reaches:** the console is there at 4 s. `demo1` plays at 6 s
  and is over between 20 and 22 s. The game draws it through the
  built-in OPENGL32 on the ToadForce. By 6 and 20 s the card counts
  2,404 and 30,525 draws, 170,233 and 1,476,468 primitives, and 82 and
  923 blits (`video.toadforce.commands`).
- **Limits:** after the demo, the console stays up and is still drawn,
  so don't count the demo's load past 20 s. At 60 s it says that the
  demo had 969 frames, with a frame rate in emulated time, which says
  nothing about how fast the emulator runs. The nine models aren't in
  the copy, and whether the pictures would be the same with them isn't
  known. `[autoexec]` starts with `CLS`, and the results depend on it:
  see below.

### Results

Build: main at 405c7409. Two runs gave the same results, with the
runner at 39032634, which didn't set `RUST_DOS_VOODOO_THREADS`. One run
from a fresh checkout of 8754a728, with its runner, which sets it to
`0`, gave them too.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 2000 | 2000000000 | 199830459 | `290f9c1896df58e3e0183488a23cec77` | `9a0d3e6fa0c73e131ed587e24ec867e5` |
| 4000 | 4000000000 | 374807888 | `1cf5ae072d76beae05ffd180d7062d9d` | `8bc394d159b7b6a41e0bf75dcbdc01b7` |
| 6000 | 6000000000 | 486982177 | `882cca092ca8c3e1b895b6712dfa4bf2` | `9e4391b8dab31c41062b6185c9135a20` |
| 8000 | 8000000000 | 553452708 | `147a852aa27ef05705e99484191f9432` | `4746bd00ceac97cb2cf612f42f7a4d96` |
| 10000 | 10000000000 | 591963708 | `fdfa9bec0337057807807c68437590c8` | `8b1c590290f976042e17845b08c7b0e2` |
| 12000 | 12000000000 | 628196447 | `52357645c68b9632e6563983e2ffbac4` | `440226a4b176c909fc6704f70ee2846b` |
| 14000 | 14000000000 | 682922907 | `3e361e9d5130b5168229704b4331a7c7` | `9606e2fe345b8d68f53beccd2da2b1c6` |
| 16000 | 16000000000 | 741647317 | `3bd25f673b9fe8cdb33aecd2eca92d08` | `36b1110610bb34e0be22ff6f88ffe4db` |
| 18000 | 18000000000 | 795369192 | `e6bf3e0322325a868a1d33e7a793ab05` | `53aded94fc64962ef1aade23971fabde` |
| 20000 | 20000000000 | 847189560 | `45cc4064326626e5594c61fc6438094a` | `f3becb70cb536c97a0501ec4134637af` |
| 22000 | 22000000000 | 895013409 | `85e1dd421402072690e2211909be27a1` | `5fea0ef505f50cf21fc21fde2bc3772b` |
| 24000 | 24000000000 | 919762032 | `85e1dd421402072690e2211909be27a1` | `7c4e8738a66897ab02d488bc34714ee8` |
| 26000 | 26000000000 | 944510688 | `85e1dd421402072690e2211909be27a1` | `d0606f960795b419d48f24a2bd9224db` |
| 28000 | 28000000000 | 969259387 | `85e1dd421402072690e2211909be27a1` | `fb05ae69b1e8d50f189525270e0995aa` |
| 30000 | 30000000000 | 994008007 | `85e1dd421402072690e2211909be27a1` | `2f62538b0d5f6c82ea6756ea15221a8a` |
| 32000 | 32000000000 | 1018756644 | `85e1dd421402072690e2211909be27a1` | `3402cfaf8723090b8903985b55e663eb` |
| 34000 | 34000000000 | 1043505348 | `85e1dd421402072690e2211909be27a1` | `da7dcdfb5ed55842323ae83d3a89d34d` |
| 36000 | 36000000000 | 1068253972 | `85e1dd421402072690e2211909be27a1` | `ece0fa31ea42dd717b581443eba0bffa` |
| 38000 | 38000000000 | 1093002613 | `85e1dd421402072690e2211909be27a1` | `b12dc3f5c2f9e5f8c6bfdd7ae762e086` |
| 40000 | 40000000000 | 1117751422 | `85e1dd421402072690e2211909be27a1` | `019889d49ae5487a2bbf4157788fff27` |
| 42000 | 42000000000 | 1142500004 | `85e1dd421402072690e2211909be27a1` | `9dc7ced7ee0dddd53b07f5bf54019e39` |
| 44000 | 44000000000 | 1167248606 | `85e1dd421402072690e2211909be27a1` | `655feb472460e2433b87103cb146fd6f` |
| 46000 | 46000000000 | 1191997271 | `85e1dd421402072690e2211909be27a1` | `26d880d3d0f47988ec35e2fc13c2bb57` |
| 48000 | 48000000000 | 1216745894 | `85e1dd421402072690e2211909be27a1` | `fbf2b8265d2c721419944d2570547c54` |
| 50000 | 50000000000 | 1241494638 | `85e1dd421402072690e2211909be27a1` | `b37e5255015d4fe964d58ed1b2b9de0f` |
| 52000 | 52000000000 | 1266243325 | `85e1dd421402072690e2211909be27a1` | `7950fab54949c05f24580b5ca0a9d55d` |
| 54000 | 54000000000 | 1290991963 | `85e1dd421402072690e2211909be27a1` | `b92183a642e444f76cb3917a69de3ea0` |
| 56000 | 56000000000 | 1315740584 | `85e1dd421402072690e2211909be27a1` | `577336337f9863671bc6ff9d786b0005` |
| 58000 | 58000000000 | 1340489127 | `85e1dd421402072690e2211909be27a1` | `1c998f6da2ab7b6a0de0332c2ed5d9d4` |
| 60000 | 60000000000 | 1365237899 | `85e1dd421402072690e2211909be27a1` | `cec134c6cb4bfd6c3bb82c7127562d8c` |

These differ from the results that were recorded before this scene, on
95153c66, with a configuration that had no `CLS`. Those have 1,476,448
primitives by 20 s, and differ from these in the instruction count at 29
of the 30 stops, the primitives at 27 and the picture at 8 s. The
emulated times, the card's other command counts and the renderer are the
same. In private runs on 405c7409, adding only `CLS` to the older setup
gave the results here, and taking only `CLS` out of this setup (and the
runner's check that requires it) gave the older ones. Each of the two
setups gave the same results on 95153c66 as on 405c7409. "The same" in
these runs means the emulated times, instruction counts, command counts,
renderer and pictures at all 30 stops.

- The first difference is that 50,000 fewer instructions have run by
  2 s. Its likely reason, from reading the code, is that the machine
  stands still for a fixed time before each batch line. It isn't known
  which part of `CLS` changes the game, or why the game reacts to it.
- Without `CLS`, the other differences between the two setups and their
  runners changed none of these values together. They weren't tested one
  at a time. Neither was another line in place of `CLS`.
- These runs don't show which result is closer to a real PC. That a
  result repeats doesn't show that it's right.
