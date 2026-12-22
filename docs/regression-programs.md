# Regression programs by area

Which programs reach which part of the emulator, for the "Regression
check" that AGENTS.md's "Checks in proportion to the change" asks of a
pull request. Find the rows the change touches, take the programs that
reach them, and check the counter or log line the row names, so the run
counts. The tables come from the "Regression check" sections of merged
and open pull requests, cited by number (read the pull request for the
exact settings and builds), and from the fixture folders' READMEs and
the traces and `/api/stats` dumps of earlier work, which have no pull
request to cite: a count with no number is one of those.

Pick the programs by fit, not by what is ready:

- Load: the program that works the changed path hardest, in calls,
  triangles or writes a second from a counter or a trace. A program
  that passes through the path a few times a frame shows little. Time
  a light one only as the fallback, when the search finds nothing
  heavier that reaches that part of the change, and say in the
  "Regression check" that it is light, with its load and what the
  search tried.
- What only it uses: the format, mode, flag or API version the change
  touches. A program's distinctive trait counts only if the change
  touches it.
- Below the cap: a scene that runs at its frame cap reads 60 on both
  builds whatever the change costs. Prefer the heavy scenes that run
  below it (Soldier of Fortune, Soldier of Fortune II, Giants, MDK2,
  Omikron, Project IGI, Myth III, Nocturne, Redguard's ship fight),
  and time a capped one by what the cap can't hide ("Programs at their
  cap" in [comparing-builds.md](comparing-builds.md)).
- Saved states don't count toward fit, and neither does a scene that
  is already prepared. When the program that fits has no scene that
  runs, or only states too old to load, recording a plan is part of the
  check, however long the play to the scene takes. Don't skip it or
  take a weaker program instead.

Check the row's counter on the run before it counts, and say in the
"Regression check" why each program fits.

A row lists what earlier checks found, not every program that could
reach the area. When a check finds a new program that reaches a row, or
one that looked likely and doesn't, add it here in the same pull
request.

## Fixtures

A fixture is a scene of a game that a script can replay: a plan, which
plays from power-on with input at fixed emulated times. Plans run
deterministically, so main and a branch reach the same frames at the
same emulated times. A save state made from a plan is only a local cache
([test-resources.md](test-resources.md), "Save states"), and nothing
about an individual state is in this document. A state stops loading
when a save-state version moves, and one saved by main can carry main's
version of what the change moves (a texture's placement, for one).

New scenes go in the repository, in `fixtures/<program>/`, without save
states, pictures or the game's own files.
[test-resources.md](test-resources.md) says what goes there, how paths
are given and what never does. The tables give such a scene by its path,
`fixtures/<program>/<scene>.plan.json`, and `fixtures/run.py` plays it.

A scene given without that path is older, and still outside the
repository, with the game's files: on the maintainer's machine in
`<Game (Year)>\fixtures\` next to the game's `installed\` copy. A check
can use it where it is. Moving it into the repository takes the same
checks as a new scene, and changes its entries in the tables to the new
path. The tables name an older plan by the game and the file in its
folder, `name.plan.json`, or by `name` alone. Its runner (`run.py` in
the folder) starts the build hidden and muted with `--deterministic`,
sends each event while paused at its emulated time, and writes the
shots and `/api/stats` at each.

A scene that a table only describes has no plan yet, unless its row or
"Fixture scenes" gives it one or says that it runs from power-on. Its
figures came from a run of that place in the game. Recording its plan
is part of a new check that uses it.

An older scene's description (the game, its version or release, the
menu path and the times) is there so another machine can make the scene
again: install the same release, give it the same configuration, and
record a plan with the same input. When a check uses an older scene, add to
its settings the version it runs, and the XXH3-128 of each program and
library that `files.json` would list
([test-resources.md](test-resources.md)). Write "version unknown" if
it can't be confirmed. If a hash wasn't taken with the run that gave
the figures, say when it was taken. "Fixture scenes" at the end lists
the older scenes' settings, and links each committed scene's files.

Columns:

- **Program and scene**: one row a program, the best fit first. The
  committed scenes' places among the rows for the ToadForce's OpenGL
  renderer don't rank them: their totals don't show which load is
  heavier. A scene without a plan is described by its place in the
  game: recording a plan is the check's cost, and no reason to take a
  worse fit.
- **Why it fits**: its load on the path (calls, triangles, draws or
  writes, with the window they were counted over) or what only it uses
  of the area. Its frame rate on main where it runs below its cap.
- **Reached**: the counter or log line that shows the run took the
  code. `/api/stats` and `/api/status` are the debug server's
  (`docs/llm-debugging.md`), `/api/profile`'s sections are in
  `docs/profiling.md`, the recompiler's counts in `docs/dynrec.md`
  ("Statistics"), and `--trace-3d` writes a `.counts` file of the
  Direct3D and OpenGL calls and states. A run that doesn't show it only
  shows that nothing else moved, and doesn't count toward a tier.
- **Det.**: whether a `--deterministic` run reaches the code. "GL env"
  means a card's OpenGL renderer, which draws in a deterministic run
  whose window has OpenGL (check `renderer` in `/api/status`). A "no"
  beside a Voodoo card's OpenGL counters is from builds whose
  deterministic runs kept its 2D operations and reads on the CPU: they
  run there now. `cycles=auto` and `max` pick their speed from the
  host, and take the form for runs that can't be deterministic
  ("Deterministic comparisons" in
  [comparing-builds.md](comparing-builds.md)).

Under each table, "Doesn't reach" names programs a check ran and found
outside the code where they look like they would reach it.

Counts come in different units: `video.voodoo.triangles` and the
ToadForce's `primitives` count triangles, `--trace-3d` counts draw calls
(one per DrawPrimitive-style call, or per execute buffer), and
`dynrec.calls.dev` counts the translated code's calls into a device's
memory. Compare loads within a unit. Compare `primitives` only between
runs on the same ToadForce renderer, and with OpenGL, on the same GPU
and driver. For a draw that the host's GPU transforms, the OpenGL
renderer counts every triangle. The software renderer counts what is
left after clipping and culling. Which draws the GPU transforms depends
on the host too: none with OpenGL ES, and none whose shader the driver
can't compile.

## The heavy programs

The programs that load the emulator most and run below their frame cap
on the maintainer's machine. Lead with them where they reach the area;
the tables below say which areas each reaches.

| Program | Below the cap on main | Areas it reaches |
|---|---|---|
| Project IGI (2000) | Voodoo3 800x600 mission 1 12.3 fps since #2370 (7.5 before), ToadForce 640x480 18.5, `cycles=auto` | Voodoo3 HAL and the built-in Glide under it (about 4,800 draws a second, #2085), indexed draws, the HAL's extents path, ToadForce Direct3D, DirectInput |
| Soldier of Fortune II (2002) | Colombia 1 helicopter ride 47.6 fps at `cycles=max` (44.3 before #2365), Prague's cut scenes dip to 45 | OPENGL32 (22,000 draws and 2 million vertices a second, #2374), ToadForce OpenGL, the host's allocator |
| Soldier of Fortune (2000) | the TSR1 cut scene 22 to 32 fps | OPENGL32 (mostly `glBegin`/`glEnd`, #2374), ToadForce OpenGL, OPENGL32 on the Voodoo3 |
| Giants: Citizen Kabuto (2000) | beach 37 fps on the ToadForce, 48 at `cycles=max` (earlier work, whose build and setup aren't given here); 19.5 on the Voodoo3 at 150000 with the software renderer, on main at dbfee3e2, before #563 (which has the setup). That run kept full emulated speed, so the host didn't hold its frame rate. None of them used the committed plan | from earlier work without the committed plan (its build and setup aren't given here): Voodoo3 HAL (1.36 million draws, table fog), ToadForce Direct3D (stage-1 BLENDFACTORALPHA and MODULATE2X, no other program) |
| MDK2 (2000) | 50 fps at 0.87 of full speed (its limiter, #1113) | OPENGL32 (80 to 108 million calls a trace), ToadForce OpenGL |
| Omikron (1999) | dialogue 26 fps at `cycles=max` on the Voodoo3 before #852 | Voodoo3 HAL with a depth fill every frame, `cycles=auto` |
| Myth III (2001) | Defense of Yursgrad, ToadForce OpenGL, 45.4 fps at `cycles=max` (#2365) | `cycles=auto` (#2320), the host's allocator (#2365), ToadForce OpenGL |
| Nocturne (1999) | under 20 fps in play at 800x600, the menu 32 | translated writes to the ToadForce's frame buffer (121 million in 20 s), MMX, ToadForce depth fills |
| Redguard (1998) | ship fight 52 to 58 fps at `cycles=max` (#2347), 22 to 40 under `cycles=auto` and 34 at `cycles=max` on a busy host; at a fixed 300000 the emulated processor holds it at about 32 | the CPU and recompiler, its own DOS Glide into the Voodoo Graphics' registers (68 to 86 million `dev` calls in 20 s), the rasterizer's one-unit variants, `cycles=auto` |

Redguard brings its own Glide (`GLIDE2X.OVL` under DOS/4GW) and never
reaches the built-in GLIDE2X.DLL. Soldier of Fortune has no plan yet:
record one before using it. Omikron's is
`fixtures/omikron/alley.plan.json`.

## CPU, timing and memory

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| CPU interpreter | The game suite (`tests/program/game_suite.rs`, [game-suite.md](game-suite.md)), its `-normal` scenarios | blessed hashes of many real-mode programs | `/api/stats` `core` `normal` and `recompiler` false | yes |
| | Ultima VII Part Two `si.plan.json`, 14000, `core=normal` | `SI.EXE` runs in big real mode (4 GB segment limits), which `core=auto` has given the recompiler since #1724; icount 1,862,616,449 over 14 shots | icount; `frame.recompiled` 0 | yes |
| | Ultima VII: The Black Gate, Trinsic, 14000 | ends at icount 4,104,021,627 with identical shots on `core=normal`, `dynamic` and `auto` | icount | yes |
| HLT and what ends it | Prehistorik `fixtures/prehistorik/level1-start-det10000.plan.json` and Prehistorik 2 `fixtures/prehistorik-2/level1-start-det10000.plan.json`, setup `s3`, 10000 (#4018) | both reach HLT: #4018's branch ran 1% fewer instructions than main at each stop, with the same video mode and flips | icount against main | yes |
| Recompiler (dynrec), common paths | Redguard `ship-fight.plan.json`, 300000 | the heaviest CPU scene: at `cycles=max` its emulation thread is the bottleneck, 52 to 58 fps (#2347) | `/api/stats` `dynrec` (`blocks`, `instructions`, `native`, `exits`) equal on both builds, with icount | yes |
| | The Ultimate Doom and Quake's software renderer, each at the start of E1M1, 60000, 10 s (#2248) | 46 and 61 shifts by CL translated in 3 s | as above | yes |
| | Ultima VII Part Two `si.plan.json` | `INTRO.EXE` and `MAINMENU.EXE` switch to protected mode; `SI.EXE` runs 92 to 96% of its instructions recompiled in big real mode (#1724, #1726) | as above | yes |
| | The game suite's `-dynamic` scenarios | share the interpreter's goldens | as above | yes |
| | Dark Sun II and Desert Strike `intro.plan.json`, 30000, and Prehistorik 2 `level1-start-det10000.plan.json`, 10000 | `dynamic` setup from power-on, blocks with conditional jumps out | `/api/stats` dynrec and the side exit probe | yes |
| Recompiler in protected mode, a DOS extender's reflected interrupts | Alien Logic `fixtures/alien-logic/intro.plan.json`, 150000 (#1275) | DOS/4GW reflects the game's VESA bank switches to real mode, where #1275 found most of these fallbacks in play: from 25 to 95 s, `Iretd`, `Int` and `Jmp` (in every mode, from every caller) add 2,933,695, 1,163,222 and 580,075 (f4c8e5f1) | `/api/stats` `dynrec.calls.fallback_top` (`Iretd`, `Int`, `Jmp`) | yes |
| Recompiler in virtual 8086 mode | Warlords (EMS, `cycles=auto`), Ultima Underworld (EMS) (#1665) | v86 code under an expanded memory manager: `dev` 30,218 and 1,549 | `/api/stats` `dynrec` | yes |
| Recompiler, protected-mode INT and IRETD (interpreted until #1275) | Alien Legacy `fixtures/alien-legacy/install-solar.plan.json`, 60000 | its intro film calls DOS (INT 21h) and the mouse driver (INT 33h) from protected mode through DOS/4GW: from 64 to 200 s, 35,949,459 IRETD and 14,502,497 INT fall back to the interpreter (f4c8e5f1). The plan doesn't name the counter, so `compare.py` doesn't compare it: read it from both runs' saved answers | `/api/stats` `dynrec.calls.fallback_top` | yes |
| SGDT and SIDT (`store_table`) | Ultima VIII `fixtures/ultima-viii-pagan/second-run.plan.json`, 100000 (#3899) | Phar Lap's extender runs SGDT and SIDT with a 16-bit operand size in protected mode: 38 logged by 260 s, the SIDT at 03DC:0825 over 4 million times; its bases are below 16 MB. Windows 3.11's own start (no Win32s program), Alien Logic's DOS/4GW and MS-DOS 6.22's EMM386 run none (#3899) | a probe build's log line in `system::store_table` | yes |
| DPMI host: interrupts and callbacks from real mode while the locked stack is in use (nested, DPMI 1.0 section 4.3) | Rebel Assault II `fixtures/rebel-assault-2/pause.plan.json`, 100000 (#3595) | its timer handler is a thread scheduler that loads another thread's SS:ESP, and the thread calls real mode, so IRQs come in real mode with the handler off the locked stack; main shows `#GP(3070)` from 96 s | `/api/exceptions` `total` (0 is right); a probe build's log line in `push_entry` (none in main) | yes |
| | Alien Legacy `fixtures/alien-legacy/install-solar.plan.json`, 60000 (#3595) | DOS/4GW 1.97: 4,982 of 32,768 entries from real mode on the client's own stack by 246 s; the run drifts in step from 80 s, so the solar system's moving bodies differ at 236 and 246 s | as above | yes |
| Recompiler, poked code (watched bytes) | Witchaven `EGWH1.EXE`, level 1 (#2248) | 27 shift translations read their count from RAM, `watched` 143,059 on main | `/api/stats` `dynrec.watched` | yes |
| | Delta Force (built-in Windows, Voodoo3) (#847) | MMX shifts by a poked constant; no plan yet | as above | yes |
| FPU (x87) | Every 3D program; lead with Project IGI, Soldier of Fortune II, Giants | their transforms and lighting run on the FPU | no counter: equal icount and frames; a probe build's log line for the changed case | yes |
| | Beetle Crazy Cup `urock-race` (#2170) | takes denormal doubles | as above | yes |
| | Quake (#2101) | sets the control word's precision | as above | yes |
| Recompiler: FYL2X and the FPU constant loads (FLDPI, FLDL2E, FLDL2T, FLDLG2, FLDLN2) | Shipwreckers! `harbour.plan.json`, 150000 (#3037) | the C library's `log` while the harbour loads: on main d2ce3984d, 9.34 million FYL2X and FLDLN2 each fall back by `menu`+14 s, and 18,189 FLDL2E (`pow`) | `/api/stats` `dynrec.calls.fallback_top` (main), `dynrec.calls.fpu` (branch) | yes |
| | Giants `beach-inland.plan.json`, voodoo3 setup (#3037) | 949,895 FLDPI, 32,066 FYL2X and 4,353 FLDLG2 by its last stop (d2ce3984d) | as above | yes |
| | MageSlayer `demos.plan.json` (#3037) | 4,502 FYL2X and 4,123 FLDPI by its last stop (d2ce3984d) | as above | yes |
| | Enemy Infestation `prologue-credits.plan.json` (#3037) | doesn't reach them: none of the six in its fallbacks | as above | yes |
| Recompiler: FISTP of a qword into a card's memory (`fpu.rs`, `BailAcrossPages`) | MageSlayer `demos.plan.json`, voodoo3 setup, 200000 (#3100) | copies its 320x200 frame into a locked surface in the Voodoo3's memory with FILD and FISTP of qwords, in the intro film and at the title: 16,063,240 FISTP fall back by 28 s, none after (e4dd87b3d) | `/api/stats` `dynrec.calls.fallback_top` (main), `dynrec.calls.dev` (branch) | yes |
| | Hardcore 4x4 `race.plan.json`, 150000 (#3100) | doesn't reach the card's memory (0 `dev` calls by 110 s), but converts to integers with FISTP of qwords into RAM in the race (0042E1DC) | a breakpoint there; icount | yes |
| Recompiler: x87 sums (FADD, FSUB, FSUBR) in blocks translated under a control word that rounds to nearest at 24 or 53 bits, inline on x86-64 (`Gen::fpu_sum`) | Redguard `ship-fight.plan.json`, 300000 (#4118) | the heaviest: 12.4 million inline sums a second from 80 to 110 s, 0.39 million through the routine | a probe build's `dynrec.calls` `sum_inline` and `sum_routine` (#4118 says how to make it) | yes |
| | Giants `beach-inland.plan.json`, `toadforce` setup, 150000 (#4118) | 1.71 billion inline and 21 million through the routine by 284 s; 10.8 million inline a second from 266 to 276 s | as above | yes |
| | Soldier of Fortune II `opening-cutscenes.plan.json`, 150000 (#4118) | 2.30 billion inline and 1.14 million through the routine by 420 s; 8.8 million inline a second from 330 to 370 s | as above | yes |
| | No One Lives Forever `first-scene.plan.json`, 200000 (#4118) | `d3d.ren` at control word 003F: 274 million inline, 5.4 million through the routine and 14 thousand at other control words from 305 to 325 s | as above, and `sum_other` | yes |
| | Age of Empires II `aoc-menu.plan.json`, `voodoo3` setup, 150000 (#4118) | 139 million inline while it loads (40 to 90 s); in the menu, blocks run under another control word than the one they were translated under, which sends the sum to the routine: 581 thousand such sums and 6.2 million at 64 bits by 200 s | as above, with `sum_cw` and `sum_other` | yes |
| | Project IGI `m1-play-tf.plan.json`, 150000 (#4118) | light: 716 thousand inline against 1.15 billion at 64 bits, which keep the routine, by 190 s | as above, and `sum_other` | yes |
| | DOS Quake `timedemo.plan.json`, 100000 (#4118) | doesn't reach it: its 88 million sums by 110 s all run at 64 bits | `sum_other` | yes |
| MMX, SSE, 3DNow! | Nocturne `volume1-hq` (#2346) | the MMX lighting loops at 0x464CF0 and 0x465002 | `/api/profile`'s hottest guest places, `dynrec.calls.fallback_top` | yes |
| | Delta Force, `cpu=pentium_ii` (#847) | MMX shifts; no plan yet | as above | yes |
| Translated code's writes to a frame buffer | Nocturne `volume1-hq`, ToadForce with surfaces ahead on the OpenGL host (#2346) | the lighting pass's `movq` stores into the locked back buffer: 121 million device calls in 20 s on main | `/api/stats` `dynrec.calls.dev`; `/api/profile` `mapped_memory.device` and `video` | GL env for the surfaces ahead |
| | Quake's software renderer, E4M1 at 1024x768, and Terminator: SkyNET, a start at 640x480, 150000, 5 s (#2346) | VESA linear frame buffer: Quake 168 million writes in 5 s | as above | yes |
| | Enemy Infestation `fixtures/enemy-infestation/prologue-credits.plan.json`, 150000 (#2620) | a DirectDraw surface that the game locks in the Voodoo3's memory, 800x600 with 8 bits; light on main (f4c8e5f1): 2.2 million device calls in the credits from 106 to 130 s, 1.1 million in the prologue from 50 to 80 s, where the credits made 345 million on a main of #1278's time | as above | yes |
| | The War of the Worlds, ToadForce OpenGL, from power-on | 5.2 million `dev` calls in 20 s | as above | GL env |
| | Delta Force from power-on to its start screen's fade, 150000 (#2274) | a Voodoo3 desktop it locks: 132 million `dev` calls on main | as above | yes |
| | Perfect Assassin (VESA 101h), Ascendancy (640x480) (#2095, #1287) | the A0000h bank window | `mapped_memory.video` | yes |
| | Alien Logic `fixtures/alien-logic/intro.plan.json`, 150000 | VESA 101h with no linear frame buffer, under DOS/4GW: `dev` adds 27,845,040 from 25 to 95 s (f4c8e5f1) | `/api/stats` `dynrec.calls.dev`, which counts all memory that isn't plain RAM; `/api/profile` `mapped_memory.video` for the window alone | yes |
| Translated code's writes to a 3D card's registers | Redguard `ship-fight`, 300000 (#2279) | DOS Glide writes the Voodoo Graphics' registers itself: 169 million `dev` calls by 110 s, 68 to 86 million in 20 s at `cycles=max` | `/api/stats` `dynrec.calls.dev` | yes |
| | Screamer 2 (DOS, 3Dfx version), England, 300000, Up held (#2279) | about 2.6 million `dev` calls a second; no fixture folder | as above | yes |
| `cycles=auto` pacing | Redguard's ship fight, 40 s after 5 s | 22 to 40 fps on a busy host | `RUST_DOS_AUTO_TRACE=1` on stderr (the branch's trace shows the changed rule deciding); `/api/status` `activity` | no |
| | Myth III 1.3.1, Defense of Yursgrad (ToadForce OpenGL), Omikron's dialogue scene of #856 (Voodoo3, software), 4 runs a build, alternated (#2320, #2352) | a battle with many units; Omikron's speed swings with its scenes | as above | no |
| | Project IGI `fixtures/project-igi/voodoo3.conf` and `toadforce.conf` | mission 1 at 12.3 and 18.5 fps | as above | no |
| | Soldier of Fortune, the New York cut scene (Voodoo3) | where `auto` held at its 20000 floor (#1859) | as above | no |
| | Nocturne, No One Lives Forever, Grom, Black & White's name entry, Quake `timedemo demo1` (#1408) | | as above | no |
| | Omikron `fixtures/omikron/alley.plan.json`'s input (setup `voodoo3`): the main menu, the name entry, Kay'l's dialogue from `kayl`+45 s and the alley from +135 s; Grom `fixtures/grom/tutorial.plan.json`'s input (setup `toadforce`): the main menu, the load after New game and the first level | the scenes of #854, #859, #1163, #1187 and #1425 | as above | no |
| | Prehistorik 2 `prehistorik2-game.conf`, `pace.py` (#1604, #1733) | polls the retrace: too few cycles miss it | as above | no |
| | Wizardry 7 Gold, Prehistorik (#1677, #1688) | mostly halted programs `auto` once stepped up | as above | no |
| | The Sims 2's lot load from a state saved just after the move-in click; Myth III's Defense of Yursgrad and Redguard's ship fight from their timing scenes' states (#3398) | the first two measurements after a state load: the Sims 2 falls behind in the first (pace 0.57); Myth III did once, on its first load on the machine (one 840 ms frame), and not in four later loads; Redguard didn't | `/api/stats` `auto.fresh_lags`; `right after a start` in the trace | no |
| `cycles=auto`: 3dfx swaps that come after the retrace they were due at (`Activity::swap_made`) | Streets of SimCity's drive (`drive.plan.json`'s input to 140 s, then Up held), Voodoo3, `renderer=opengl` (#3338) | waits for each swap behind a full FIFO, and drops from 60 to 30 frames a second once a frame takes more than a retrace: 323 to 626 late swaps in 120 s | `/api/status` `activity.overran_retraces`; `RUST_DOS_AUTO_TRACE=1` | no |
| | Redguard's ship fight (`ship-fight.plan.json`'s input to 75 s), Voodoo Graphics (#3338) | its own DOS Glide's swaps: 188 late in 60 s | as above | no |
| | Hardcore 4x4's race (`race.plan.json`'s input to 95 s, then Up held), Voodoo3 (#3338) | 0 to 67 late in 60 s, where `auto` stepped down past what its frames need | as above | no |
| | Leadfoot's Glide race (`glide-race.plan.json`'s input to 156 s, then Up held) (#3338) | none late in 60 s at about 113,000: no run has shown it reaching the rule | as above | no |
| | Star Wars Galactic Battlegrounds, a skirmish battle and the first campaign at 1280x1024, ToadForce (#2805) | blits the whole screen to the primary surface on each pass of its main loop, most of them unchanged: 18 blits a second at 150000 and 170 at 500000 for 13 to 14 pictures | `/api/status` `activity` `presents` and `repeats` | at a fixed speed; `auto` no |
| | Magic and Mayhem `fixtures/magic-and-mayhem/installed/battle.plan.json` (patch 1.1), setup `s3`, 150000 (#2805) | CPU blits of its frames to the primary surface: 10 a second in the battle, 441 unchanged ones before it | as above | yes |
| | Galapagos `fixtures/galapagos/menu-open.plan.json`, setup `svga`, 150000 (#2805) | GDI's repaints of the shown picture: 196 by 44 s, 4 of which change nothing | as above | yes |
| | Alien Earth `fixtures/alien-earth/films.plan.json`, setup `toadforce` (#2805) | doesn't reach the shown picture's writes: it flips (`presents` 0) | as above | yes |
| | Dark Omen intro and campaign film, Prehistorik 2, Johnny Castaway, G-Police, Iron Assault, Encarta 97's Cheetah AVI, Doom's attract demos (#1982); real-mode loads of Alley Cat, Prince of Persia, Stunts, Commander Keen 4, Quest for Glory I, Wing Commander, Ultima VI, Lemmings, Loom, Indiana Jones 4, Civilization (#770) | films and loads | as above | no |
| | Bugfixed, `--no-config`, 170 s from power-on; Prehistorik 2, Pirates!, Ultimate Domain and Serpent Isle, 120 s with no input (#2849) | a real-mode program's 32-bit code: Bugfixed counts 42 million by 170 s and its fade runs without frames; Prehistorik 2 counts 1, Pirates! and Ultimate Domain 0; Serpent Isle 1,305, but `auto` treats it as protected mode | `code386=` in `RUST_DOS_AUTO_TRACE=1`'s lines | no |
| `cycles=max` pacing | Soldier of Fortune II, the start of Colombia 1's helicopter ride, `sof2-play-max.conf` | 47.6 fps since #2365 (44, p10 38, before it), below the cap | `/api/profile` Win32 calls in busy time, halted share | no |
| | Zanzarah `first-room-play`, Myth II 1.8.5 Willow Creek, Railroad Tycoon II's Smacker intro, Max Payne's intro and 3D menu (#2121) | films, menus and a battle | as above | no |
| The DOSBox import's `cycles` (and `CONFIG -SET cycles`) | Jungle Jack (eXoDOS), `fixtures/jungle-jack/scroll_check.py` (#3110) | eXoDOS sets `cycles=max`; a DOS/4GW game whose scroll jumps at rust-dos's `max` | the imported profile's `cycles` line; `/api/status` `cycles_per_ms` | no |
| | The Blues Brothers (1991, eXoDOS), into the first level (#3110) | a real-mode EGA game with `cycles=max`: `auto` holds it at 3000 to 8588 | as above | no |
| Idle skip | Wizardry 7 Gold, a walk in the forest and a fight with Bambiphoots, 112500 | the most proofs found: 67,590 to 71,269 in the walk, 15.5 billion instructions skipped | `/api/stats` `idle_skip` (`proofs`, `skipped`, `modelled`, `failed_by`) equal, with icount | yes |
| | Tribal Rage, the campaign's zone, 112500, 30 s (#2253) | count proofs following `GetTickCount` in an MFC idle loop | as above | yes |
| | Tonka Construction 2 `fixtures/tonka-construction-2/desert.plan.json`, 150000 (#4243) | 44 proofs and 3,691,816 instructions skipped in 10 s between `desert-start` and `desert-end` during `GetTickCount` polling | `/api/stats` `idle_skip` (`proofs`, `skipped`) and `[W32]` for `GetTickCount` | yes |
| | Serpent Isle `fixtures/serpent-isle/start.plan.json`, 14000 (#2447) | DOS: 48,750 proofs and 607,740,971 instructions skipped up to 70 s, and 12 proofs fail with `counter`. The plan doesn't save `/api/stats`, so add it to the answers in a copy | as above | yes |
| | Civilization II: Multiplayer Gold Edition, loading its Midgard scenario, 112500 (#2447) | Win32: at 38 s from power-on, bed989ed shows another screen with the skip on than with it off (`modelled` 70, 5 proofs fail with `counter`). With #2447 both show the same (0 and 50). Compare the skip on and off | as above | yes |
| | Zanzarah `first-room-play` (#2253) | the only proofs that reach `QueryPerformanceCounter` | as above | yes |
| | War of the Worlds (ToadForce) from power-on, Escape at 50 s, 150000; Metal Marines, the title, 60000; Biosys, the menu, 100000 (#2327) | Win32, Win16 and a DirectDraw menu | as above | yes |
| | Wages of War `fixtures/wages-of-war-installed/intro.plan.json`, 100000 (#2618) | a movie wait of LoadCursorA, SetCursor, timeBeginPeriod, timeGetTime, timeEndPeriod and PeekMessageA in each pass: 8.2 billion instructions skipped up to 90 s | as above, and `/api/profile` calls of those functions | yes |
| | Warlords and Ultima Underworld with EMS (#1665) | DOS loops in v86 mode: 42,440 and 10,523 proofs | as above | yes |
| | Ultimate Domain `fixtures/ultimate-domain/new-game.plan.json`, 50000 | a real-mode game with EMS, in v86 mode under the built-in monitor: 8,341 proofs and 345,967,277 instructions skipped on the map, from `map`+5 s to `map`+50 s (77c2c456) | as above | yes |
| | Alien Legacy `fixtures/alien-legacy/install-solar.plan.json`, 60000 | DOS/4GW programs' loops in protected mode: 20,195 proofs and 918,177,240 instructions skipped by 200 s, in SETSOUND and the game's intro, and 22,670 and 1,017,376,216 by 246 s, after the menu, the welcome and the bridge (f4c8e5f1). The plan names only `proofs` and `skipped`, so read the rest from both runs' saved answers | as above | yes |
| | Black & White `prologue` to 175 s, 100000 (#2253); Wizardry Gold's `PeekMessage` loop (#1711) | | as above | yes |
| | Warhammer 40,000: Chaos Gate `fixtures/chaos-gate/intro-menu.plan.json`, 200000 (#2953) | its logos' and film's frame wait calls `PeekMessageA`, `SetCursor(NULL)` and `timeGetTime`: by 90 s, 11.76 billion instructions run on main (df6d0243), 1.49 billion once `SetCursor` of the cursor that is set ends no proof (a71d7918). Since #2954 the game also converts its sounds after the film: 2.03 billion (2ec1064b) | as above | yes |
| | Shadow of the Horned Rat `fixtures/warhammer-shadow-of-the-horned-rat/intro.plan.json`, 100000 (#2953) | five `SetCursor` calls in the plan, the last with the cursor that is set | `[W32]` `SetCursor` lines | yes |
| | The Magic School Bus Explores the Solar System, `fixtures/magic-school-bus-solar-system/moon-notebook.plan.json` (setup `win98se`), 20000 | Win16: 3,733 proofs and 72,600,992 instructions skipped up to 120 s from power-on, and the same totals at 355 and 365 s (bed989ed). From 355 to 365 s, in the Moon's notebook, 16 more proofs fail, all at a service | as above | yes |
| | Monster Truck Madness's setup (`SETUP.EXE` from the 1996 CD, built-in 98 SE, empty C:), `svga_voodoo3`, `pentium_ii`, 64 MB, 150000, OK on the welcome dialog at 26 s (#3197) | Win16: its wait for ACMSETUP.EXE calls `USER.FindWindow` (thunked to `FindWindowA`) and `PeekMessage` in every pass: by 40 s, 5,994,524,748 instructions run on main (1e7ceaeaa), 3,907,487 run and 5,990,617,261 skipped in 40,690 proofs once FindWindowA ends no proof (28183cf6a) | as above, and `/api/stats` `win32_calls` (`traced`) | yes |
| Win32 heap | Beetle Crazy Cup `urock-race`, 150000; Demolition Racer's car select and race start, 60000; Max Payne `intro-menu` (ToadForce GL env), 150000 (#2191) | growable heaps, 37 to 122 heap calls | `[W32]` log: `HeapCreate` with no maximum, heap calls and addresses | yes |
| | Leadfoot's races (#2185) | the heap fault #2191 fixed | as above | yes |
| | Beetle Crazy Cup `urock-race` (#2486) | 16 plain system-memory surfaces, all in process-heap blocks with #2486 (addresses ending in 008); 533 heap calls from 60 to 80 s | as above, and `/api/win32/ddraw` | yes |
| | Luftwaffe Commander `fixtures/luftwaffe-commander/flynow.plan.json`, 50000 (#4496) | the most MSVCRT `malloc` and `free` calls over a heap of thousands of blocks: tens of thousands of each a second in flight; the Win32 calls go from 1,840,451 at 27.9 s to 7,544,162 at 62.9 s (5a8e4794) | `/api/stats` `win32_calls`; `/api/profile` (`MSVCRT.malloc`, `MSVCRT.free`) | yes |
| The host's allocator | Soldier of Fortune II, the start of Colombia 1's helicopter ride, `cycles=max` | its ride went from 44 to 47.6 fps with mimalloc (#2365) | host time only: process CPU time, `frame.cpu_use` | no |
| | Myth III's Defense of Yursgrad, Myth II's Willow Creek (ToadForce, `cycles=max`), The Ultimate Doom, the start of E1M1 (#2365) | | as above | no |
| KERNEL32's TIB: TLS and the last error | Rage Rally `goldstone-race` (#2250) | 84,794 `TlsGetValue` traps in the window on main | `/api/profile` `hle` calls of `TlsGetValue`, `GetLastError`, `SetLastError` | yes |
| | Demolition Racer `race-a68d9c59` (#2250) | | as above | yes |
| Win32's per-call path (`stubs::call`: arguments, trace, mapping sweep) | Oni `fixtures/oni/training.plan.json`, 200000 (#2666) | 238,102,311 calls with a file mapping open by 300 s, about 1.09 million a second in the level | `/api/stats` `win32_calls` (`with_mappings`, `mapping_sweeps`, `traced`, `caller_reads`) | yes |
| | Myth III 1.3.1 `yursgrad-battle-450k` (#2666) | 1,008,905 traced calls in the fight (245 to 275 s), no file mappings | as above | yes |
| | GLQuake `timedemo`, 100000; Rage Rally `goldstone-race`, 150000 (#2666) | 35.9 and 3.3 million traced calls, no file mappings | as above | yes |
| | Alien Earth `fixtures/alien-earth/films.plan.json`, 112500 (#2730) | 599,631,113 calls by 115 s, all but 773 with 19 file mappings open, in its films' loop | as above | yes |
| | Tonka Construction 2 `fixtures/tonka-construction-2/desert.plan.json`, 150000 (#4243) | From `desert-start` to `desert-end` (10 s), 18,975,970 calls, 18,921,968 traced and 18,764,586 caller reads, no file mappings | as above, plus `[W32]` for `GetTickCount` at `00481E6E` | yes |
| USER32's asynchronous input reads (GetAsyncKeyState, GetCursorPos) | Alien Earth `fixtures/alien-earth/films.plan.json` and `keys.plan.json`, 112500 (#2730) | 492,901,272 reads by 115 s in its films, 37 GetAsyncKeyState calls a pass; `keys` presses Escape in three films and clicks New. The plans name only `calls` and `with_mappings`, so read the rest from both runs' saved answers | `/api/stats` `win32_calls` (`device_reads`, `device_polls`) | yes |
| | Shadow of the Horned Rat `fixtures/warhammer-shadow-of-the-horned-rat/intro.plan.json`, 100000 (#2730) | GetAsyncKeyState(VK_LBUTTON) and (VK_RETURN) about 5,300 times a second each in its film: 196,891 reads by 20 s | as above | yes |
| USER32's GetInputState | NFL Football for Windows `fixtures/nfl-football/title.plan.json`, setups `depth8` and `depth16`, 100000 (#4013) | polls for keys and buttons without removing mouse movement before the logo: on main the window stays black and the log shows GetInputState returning 1 about 2.9 million times a second; with #4013 the animated title is up by 5 s | Win16 USER.GetInputState at 04FF:1ED2 and USER32.GetInputState in the log; the picture and `idle_skip.skipped` at each stop | yes |
| USER32's MsgWaitForMultipleObjects after a PeekMessage with PM_NOREMOVE | Rage Rally's setup (`SETUP.EXE` on its CD), built-in 98 SE, Voodoo3, Pentium II, 128 MB, automatic cycles: Enter at the language dialog (#4013) | waits for INSTMSIA.EXE with MsgWaitForMultipleObjects on the process and an unfiltered PM_NOREMOVE peek after each wait, with a key queued behind a posted message | the "Restart" dialog after "Configuring Windows Installer"; `MsgWaitForMultipleObjects` at 0040FB7E in the log | no |
| USER32's GetQueueStatus, and MsgWaitForMultipleObjects that returns for input | Omikron `fixtures/omikron/alley.plan.json`, 150000 (#4013) | its film graph waits with QS_ALLINPUT and INFINITE, and one of its 7 waits returns 1 for input; GetQueueStatus(QS_POSTMESSAGE) 3 times, with 10,232 PeekMessageA and 202 GetMessageA calls | `MsgWaitForMultipleObjects` at 0048F897 and `GetQueueStatus` at 004B85E8 in the log, their arguments and results | yes |
| USER32's mouse messages: WM_NCHITTEST as the thread takes each one, and the message it makes | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#3010) | the plan's click on the launcher's Play Game: WM_NCHITTEST to the button (ButtonWndProc answers HTCLIENT), then to the game's DirectDraw window, 2 sends by `paused`+8 s | `[W32]` `SendMessageA(..., 00000084, ...)` | yes |
| USER's menus: a menu bar's tracking and its owner-drawn items | Rodent's Revenge (Win16), built-in 98 SE, `cpu=pentium`, 32 MB, `--deterministic` at the default cycles: a click on Game at 11 s, Right twice, Escape twice (#3288) | the bar's selection moves over its three titles, which tracking draws again one item at a time | the bar's highlighted title in the shots at 13, 16 and 19 s | yes |
| | Monster Truck Madness, built-in 98 SE, `svga_voodoo3`, `windows_color_depth=8`, 200000: a click at 8,8 at 91 s, Escape at 96 s (#3288) | the only menu bar with owner-drawn items (four, through `ModifyMenuA`): WM_MEASUREITEM and WM_DRAWITEM for the bar | its titles side by side in the 90 s shot | yes |
| Win32 threads' priorities: ResumeThread and preemption | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#2784) | a thread at `THREAD_PRIORITY_HIGHEST` resumes a time-critical one again and again; with #2784 one of those calls switches to it | `[W32]` `KERNEL32.ResumeThread(...) = (no return)` | yes |
| The Win32 loader's page protections: the pages of the IAT and the import descriptors left writable in a read-only section (`open_import_pages`) | Diablo (CD, 2000 rerelease) `fixtures/diablo/tristram.plan.json`, 200000 (#3289) | `Diablo.exe` has MSVC's layout: the IAT at the start of `.rdata` (0047B000) and the descriptors at 00483064; the scene's 13 stops are identical on main and the branch | `/api/memory/dump` of 0047B000-00484FFF at 20 s: flags 7 for 0047B000 and 00483000 on the branch, 5 for every page on main | yes |
| Game fixes that patch a Win32 program's code as it loads (`game_fixes`, `Kind::Win32ProgramAtLoad`) | Fur Fighters 1.2 `fixtures/fur-fighters/level-start.plan.json`, setup `voodoo3`, 200000 (#4540) | the fix rewrites the game's pool reset at 0053EF49 as `FURFIGHTERS.EXE` loads, and the front end and the level start both run it: from `menu` on, each stop has 21 to 35 more instructions than main (7 a reset: the effect list is empty at each, so no node is removed), with the same pictures at all 17 shots | `[game fix] fur-fighters-level-effects: ... patched as it loads` in the log; icount against main | yes |
| Debug registers (MOV to and from DRn) | Windows 98 SE booted from its own disk image (`win98.img`), `svga_s3`, `pentium_ii`, to the desktop (#3635) | its VMM writes DR0-DR3, DR6 and DR7 and reads DR6 as it starts | a probe build that logs `write_debug_reg` and `read_debug_reg` | no |
| The RAM's size as a game launched at the prompt starts and ends (`hardware::resize_memory`) | Star Trek Deep Space Nine: The Fallen, its package dropped on a 16 MB configuration, profile `memsize=512`, Voodoo3, Glide and OpenGL (#3655) | the built-in Windows' heap: on main the game fails to start on 16 MB | `[CONFIG] 512 MB of memory (memsize)` after the configuration's line; `[W32] Started` with the memory left | no |
| | Alien Logic, its package dropped on a 16 MB configuration, profile `memsize=32`, `svga`, 150000 (#3655) | DOS/4GW takes its memory from XMS and DPMI, which read the new size | `/api/status` `memory.mb` 32 with `program` ALIEN.EXE | no |

Doesn't reach:

- Watched bytes: Doom, Quake, Z, Bedlam poke no shift count and have
  no watched exits (#2248).
- 3DNow!: no program at hand is known to use it (`cpu=k6_2`, #103).
- Debug registers: Grom (SecuROM 4.84), from power-on with a disc
  image that has no DPM data, reads and writes none in 120 s (#3635).
- Translated writes to a frame buffer: Max Payne, MDK2 and Black &
  White on the ToadForce, `dev` 0 in 20 s and `mapped_memory.device` 0.
  Myth II `willow-creek-play`: no `dev` calls (#2346).
- Translated writes to a 3D card's registers: every program that draws
  through the built-in GLIDE2X.DLL or a Direct3D HAL, whose Rust code
  writes the card. GLQuake through MiniGL makes no `dev` calls
  (#2279), nor do Leadfoot's Glide race and Rage Rally in 20 s. Outlaw
  Racers `menu-race` reaches the check through its own few device
  writes, about 13,000 a second (#2279): too light to show a cost.
- Idle skip: Outlaw Racers `intro-film`, MechCommander's intro and
  menu, Max Payne `intro-menu` and MDK2 `demo` show no count proof
  (#2253).
- Idle skip's cursor, icon and timer-period services: Tribal Rage's
  campaign zone and Wizardry 7 Gold's forest walk call none of
  LoadCursorA, LoadIconA, SetCursor, timeBeginPeriod or timeEndPeriod
  in their windows (#2618).
- `SetCursor` of the cursor that is set: Galapagos `menu-open` calls
  only `SetCursorPos`, and Sorry! `four-computers` calls `SetCursor`
  once, with another cursor (#2953).
- FindWindowA in an idle loop: Age of Empires Gold Edition's setup
  (5 calls to its license page) and 3D Ultra Pinball Thrillride (2 to
  its menu) call it outside any loop a proof tries (#3197).
- TLS: Beetle Crazy Cup `urock-race`, no TLS calls and one
  `GetLastError` (#2250).

## Display cards

The Voodoo cards are drawn by two layers. The card (`src/voodoo`)
takes register writes and rasterizes; every program on a Voodoo
reaches it. The built-in GLIDE2X.DLL and GLIDE3X.DLL (`src/win32/glide`)
are 3dfx's library on the built-in Windows: Windows Glide games call
them, and the Voodoo3 Direct3D HAL (`ddraw::d3d::hal`) and the built-in
OPENGL32 on a 3dfx card draw through them too (`glide::api`). DOS Glide
games link their own Glide (`GLIDE2X.OVL` under DOS/4GW) and write the
card's registers from translated code: they reach the card and never
the built-in DLLs.

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| VGA modes and text | Knights of Xentar `title-newgame.plan.json`, 20000 | mode 12h with the CRTC at 400 lines, the only one | `/api/status` `video` mode; `mapped_memory.video` | yes |
| | Ultima VII Part Two `si.plan.json`, 14000 (#2189) | mode 13h with the DOS mouse | as above | yes |
| | Prehistorik 2 `level1-start-det10000.plan.json` | flips by the CRTC's start address every frame | as above | yes |
| | A-Train's map (#1476) | EGA planar through the EGA Register Interface | as above | yes |
| | Ultimate Domain `fixtures/ultimate-domain/new-game.plan.json`, 50000 | mode 0Eh (EGA 640x200, 16 colours) drawn through the ports: 404,953 writes to 3C4h-3CFh in the 299,993,167 instructions from instruction 9,061,500,056 (between `map`+34 s and `map`+50 s; the port log turned on with `{"enabled":true,"clear":true,"capacity":3000000,"ports":"03C4-03CF"}` while the plan ran, and read before it dropped an entry), 62,495 of them to the map mask and 61,479 to the data rotate (77c2c456) | as above; a port log of 3C4h-3CFh | yes |
| | HWiNFO for DOS (#2062) | text with a loaded font | as above | yes |
| | Hercules and Tandy: Xenon 2, the menu on each; 4x4 Off-Road Racing, a race on each; Demon Stalkers, level 1 on the Tandy | the only scenes on those machines | as above | yes |
| | The game suite's CGA, EGA and VGA scenarios | blessed hashes | as above | yes |
| | Dark Sun II `dark-sun-2/intro.plan.json`, 30000 | mode 13h opening logos | `/api/status` video mode 19 and DSUN.EXE | yes |
| | Desert Strike `desert-strike/intro.plan.json`, 30000 | mode 13h CD intro | `/api/status` video mode 19 and DESERT.EXE | yes |
| The VGA's pixel panning, latched at the end of the vertical retrace (Attribute register 13h) | Prehistorik 2, power-on to level 1 and the walk of `level1-start-det10000.plan.json`, 10000, frames every 20 ms from 38 to 52 s (#3132) | pans mode 0Dh every frame: 720 writes of the register in that stretch, each 4 to 5 µs into the retrace, before the Start Address for the next frame | a probe build's log of the register's writes | yes |
| | Jungle Jack, `fixtures/jungle-jack/scroll_check.py` (#3132) | writes the panning and the Start Address together during the display, for the next frame | as above | no |
| Video memory's bus time (`bus::video_bus`) | Bugfixed, the demo with `fixtures/bugfixed/probe-fadeprb/`, 52800 (#2894) | a REP MOVSD of 64,000 bytes into mode 13h each frame, which the fade after the morph times with the RTC's counter: on main 19 passes and 12.2 s, on the branch 14 passes and 0.37 s (b939a63e) | the probe's samples in the copy and its passes (`parse.py`) | yes |
| | Serpent Isle `fixtures/serpent-isle/start.plan.json`, 14000 (#2894) | mode 13h on the Voodoo3 on AGP: 820,590,958 instructions to 70 s on main (4fb6dfc2), 789,035,571 on the branch (b939a63e) | `icount` at equal emulated times | yes |
| | Ultimate Domain `fixtures/ultimate-domain/new-game.plan.json`, 50000 (#2894) | EGA planar mode 0Eh: from `map` to `map`+10 s, 447,845,395 instructions on main (4fb6dfc2), 327,950,480 on the branch (b939a63e) | as above | yes |
| | Alien Logic `fixtures/alien-logic/intro.plan.json`, 150000 (#2894) | VESA 101h through the A0000h window: 13,093,208,483 instructions to 95 s on main (4fb6dfc2), 12,459,083,461 on the branch (b939a63e) | as above | yes |
| DOS console output in CGA graphics modes (`console_by_bios`), the shell's CLS | Bilingual Adventure `fixtures/bilingual-adventure/title.plan.json`, 20000 (#2810) | prints its title through DOS (INT 21h AH=40h to handle 1) in the CGA's 640x200 mode; `[autoexec]` types CLS in the 80-column text mode | `/api/status` `video` mode; `[MAIN] Processing Command: CLS` | yes |
| | Civilization `fixtures/civilization/new-game.plan.json`, `svga.conf` (#2810) | `[autoexec]` types CLS in the 80-column text mode before the game | `[MAIN] Processing Command: CLS` | yes |
| The video BIOS's characters in graphics modes (`video::pixels::glyph_row`: INT 10h AH=08h, 09h, 0Ah, 0Eh) | The Monuments of Mars `fixtures/the-monuments-of-mars/title-level.plan.json`, setups `mars1` to `mars4`, 3000 | mode 4 with its own INT 1Fh table: the volume's name and the status bar in characters 80h-FFh through AH=09h | `/api/status` `video` mode; the HLE profile's INT 10h AH=09h | yes |
| | Shamus (1984), the title from power-on, `svga`, 3000; no committed plan | mode 4 text through AH=0Eh: 110 calls by 6 s | the HLE profile's INT 10h AH=0Eh | yes |
| | Ultima I `fixtures/ultima-1/new-game.plan.json`, 3000 (#3517) | mode 0Dh: all its text, from the menus to the map, through AH=0Eh: 738 calls by 20 s | the HLE profile's INT 10h AH=0Eh; with a build that writes other registers there, the instruction counts | yes |
| | Bilingual Adventure `fixtures/bilingual-adventure/title.plan.json`, 20000 | the CGA's mode 6 title through DOS's console, which draws with AH=0Eh | `/api/status` `video` mode | yes |
| What the BIOS's character output leaves in the Map Mask in the planar modes | 1st Person Pinball `fixtures/1st-person-pinball/name-entry.plan.json`, 300 (#3517) | draws the name's label and box with a copy of its own that doesn't set the mask, after AH=09h | the box in the picture `name-empty` | yes |
| The shell's start of a program, COMMAND.COM's transient part, the CR LF at a batch file's end | Bilingual Adventure `fixtures/bilingual-adventure/quit.plan.json`, 20000 (#2840) | `S76M.EXE` runs `COMMAND.COM /C C:` as it starts, from `AD.BAT`, and the `prompt` stop shows the end of the batch file | `[MAIN] COMMAND.COM's transient part stands in at`; `[DOS] Loading Z:\COMMAND.COM` | yes |
| | Civilization `fixtures/civilization/new-game.plan.json`, `svga.conf`; Doom `fixtures/doom/waits.plan.json` (#2840) | started by the shell from `[autoexec]`, with the free block's top 44 KB in the stand-in; Civilization's answers hold the first MB of memory, where the stand-in shows | `[MAIN] COMMAND.COM's transient part stands in at` | yes |
| VESA modes | Quake's software renderer, E4M1 at 1024x768 and E2M1 at 800x600, and Terminator: SkyNET, a start at 640x480 (#2346) | linear frame buffer at 1024x768, 800x600, 640x480 | `/api/status` `video`; `mapped_memory.device` | yes |
| | Ascendancy, Perfect Assassin (#2095, #1287); Z in 640x400 | the bank window | `mapped_memory.video` | yes |
| | Amok (DOS), `fixtures/amok/level1-dos.plan.json`, 150000 | VESA 110h (640x480, 15 bits) through the bank window, with no linear frame buffer, flipping pages by the VBE display start: 2882 flips by 82 s (f4c8e5f1) | `/api/status` `video.vbe`, `activity.flips` | yes |
| | The Sims `fixtures/the-sims/live.plan.json`, 200000 (#2947) | VESA 114h (800x600, 16 bits) on the ToadForce with its software renderer, flipping pages once a frame: 12,236 flips by 315 s | `/api/status` `video.vesa_rows`, `activity.flips` | yes |
| | Alien Logic `fixtures/alien-logic/intro.plan.json`, 150000 (#2947) | VESA 101h (640x480, 256 colours) through the bank window | `/api/status` `video.vbe.mode`, `video.vesa_rows` | yes |
| | Are You Afraid of the Dark? The Tale of Orpheo's Curse (DOS CD), the intro from `AFRAID.BAT`, `svga`; no plan yet (#3278) | VESA 101h with its lines made 1024 bytes long by a write of CRTC 13h after the mode set | `/api/status` `video.vbe.pitch` (1024) | yes |
| Voodoo Graphics and Voodoo2, the card's rasterizer | Redguard `ship-fight.plan.json`, 300000 (#2294, #2347) | the heaviest DOS Glide load: 2,946,909 triangles by 110 s on a Voodoo Graphics with two texture units, 52 to 58 fps at `cycles=max` (#2347) | `/api/status` `video.voodoo.triangles`; a probe build's counts of the variant or setup changed | yes |
| | GLQuake through 3dfx's MiniGL on a Voodoo2, attract demo from power-on, 150000 (#2356) | 4,440,707 triangles to 70 s; the Voodoo2's two units | as above | yes |
| | Leadfoot `glide-race.plan.json` on the Voodoo3 | 6,565,762 triangles to 168.65 s | as above | yes |
| | Screamer 2 on a Voodoo Graphics (#2279) | DOS Glide; no fixture folder | as above | yes |
| Voodoo texture setup (multibase, trilinear) | Leadfoot `glide-race` (#2294) | the only program found that sets either | probe build's counts of multibase and trilinear setups | yes |
| Voodoo draw variants (one or two texture units) | Leadfoot `glide-race.plan.json` to 168.65 s, 150000 (#2347) | two-unit triangles that use both units (7 million in #2347's run, before the plan's clicks waited 50 ms) | probe build's counts of triangles by variant | yes |
| | Redguard `ship-fight` (#2347, #2356) | 2.6 million two-unit triangles whose unit 0 ignores unit 1 | as above | yes |
| | GLQuake MiniGL attract (#2356) | 2,690,663 generic triangles of 4,440,707 | as above | yes |
| | Rage Rally `goldstone-race`, Beetle Crazy Cup `urock-race` (#2356) | 5,669,465 and 6,226,418 triangles through the HAL's colour path | as above | yes |
| The Voodoo software renderer's workers: their check for shared memory (`src/voodoo/workers/order.rs`), with two or more workers | Beetle Crazy Cup `fixtures/beetle-crazy-cup/urock-race.plan.json`, 150000, `--voodoo-workers default` (#2491) | the most triangles whose texels the check looks at: 516,785 of 9,337,785 from 90 to 150 s, and 26,081 full checks | a probe build's counts (`fixtures/probe-voodoo-order/`): `texels`, `full` and `shortcut` | yes |
| | Rage Rally `fixtures/rage-rally/goldstone-race.plan.json`, 150000, `--voodoo-workers default` (#2491) | of 1,331,273 triangles from 58 to 68 s, 37,946 have their texels looked at and 8,372 get the full check | as above | yes |
| | Redguard `fixtures/elder-scrolls-redguard/ship-fight.plan.json`, 300000, `--voodoo-workers default` (#2491) | mostly the check's shortcut: it lets 2,136,548 of 2,139,559 triangles through from 80 to 110 s. The other 3,011 get the full check, none with texels in the frame buffer's memory | as above | yes |
| Built-in GLIDE2X.DLL (`src/win32/glide`) | Leadfoot `glide-race.plan.json`, 150000 | the heaviest Glide load: 6.6 million triangles to 168.65 s; the only program with multibase and trilinear (`grTexMultibase`) | `[W32]` GLIDE2X lines in the log; `video.voodoo.triangles` | yes |
| | GLQuake through 3dfx's MiniGL (`quake-gl-minigl.conf`: `windows_replaced_dlls=opengl32`), Voodoo2, attract demo, 150000 (#2356) | MiniGL imports GLIDE2X: 4.4 million triangles to 70 s, the Voodoo2 and fog tables (`guFogGenerateExp`) | as above | yes |
| | Project IGI `m1-play-800.plan.json` (Voodoo3 HAL) | every HAL triangle goes through `glide::api::draw_triangle`; the `voodoo` zone is a fifth of its busy time (#2380) | `/api/profile` zone `voodoo`; `video.voodoo.triangles` | yes |
| | Test Drive 4 (`TD4_3DFX.EXE`), a race on a Voodoo2 and on a Voodoo3 | the only program that reads the back buffer with `grLfbReadRegion` every frame (#1169), and `grSstControl` around races (#437); about 390 blended draws a frame | as above | yes |
| | Myth: The Fallen Lords (Glide, Voodoo3), Crow's Bridge | the most texture downloads: about 2,800 `grTexDownloadMipMap` a second, palettized textures (`grTexDownloadTable`) (#404, #560); no plan yet | as above | yes |
| | Unreal Gold's Glide renderer, flyby | `grDrawPolygonVertexList`, 75 Hz refresh (#1157); no fixture folder | as above | yes |
| | Sub Culture `SC3DFX.EXE`, at the start | a linear frame buffer copy loop about 30% of busy time (#263); the only points (`grDrawPoint`); no plan yet | as above | yes |
| | Actua Soccer 2 (`FOOTWIN.EXE`) | the only antialiased triangles (`grAADrawTriangle`, 720,000 in a run's log); imports `grSstStatus` but calls it in neither the menus nor a Friendly on a Voodoo3 (#2811); no fixture folder | as above | yes |
| | Hardcore 4x4 (`4X4.EXE`), a race on a Voodoo3 | the only program found that reads `grSstStatus` itself: before each frame it waits for the memory FIFO's free entries (#2807, #2811); no fixture folder | `[W32]` `GLIDE2X._grSstStatus` lines | yes |
| | Carmageddon II `fixtures/carmageddon-2/nice-beaver.plan.json`, 150000 | 931 write locks of the back buffer (`grLfbLock`), 581 `grLfbWriteRegion` calls and 1,224,267 triangles by 62 s, through the menus into the race (f60ed916b) | `[W32]` GLIDE2X lines; `video.voodoo.triangles` | yes |
| | Montezuma's Return `fixtures/montezumas-return/glide-menus.plan.json`, 150000 (#3728) | every 2D screen of the 3Dfx version is one `grLfbWriteRegion` of the whole 800x600 screen a frame: by 90 s, 1,024,027,408 bus writes on main ab752199a; 124,965,008 bus writes and 449,531,200 dwords in runs with #3731 | `video.voodoo.bus_writes`, `write_runs` and `run_writes` | yes |
| | Jane's F-15 1.02F, `fixtures/janes-f15-flight/takeoff.plan.json`, Voodoo3, 100000 (`c089430ea`) | 176,570 triangles and 38,006,536 bus writes from +10 to +20 s after the Takeoff side cockpit view appears, with `grDrawPoint`, `grDrawLine` and `grTexDownloadTablePartial` | `[W32]` `GLIDE2X` lines; `video.voodoo.triangles` and `bus_writes` | yes |
| | Jane's WWII Fighters `fixtures/janes-wwii-fighters/fly-now.plan.json`, Voodoo3, 100000 (`43c733ab9`) | 332,228 triangles and 611,377 bus writes from 75.003 to 85 s while banking in Fly Now; cockpit, chase and in-flight map | `[W32]` `GLIDE2X` lines; `video.voodoo.triangles` and `bus_writes` | yes |
| | Jane's Longbow 2 2.07F, `fixtures/longbow-2/instant-action.plan.json`, Voodoo3, 100000 (`66bcc93a`) | 638,074 triangles and 428,869 bus writes from 55 to 75 s, cockpit and chase in Instant Action, with `grDrawPolygonVertexList`, `grDrawLine` and `grFogTable` | `[W32]` `GLIDE2X` lines; `video.voodoo.triangles` and `bus_writes` | yes |
| | M1 Tank Platoon II `fixtures/m1-tank-platoon-2/glide-battle.plan.json`, Voodoo3, 150000 (`f4a989491`) | the only program in this list that draws through `guDrawPolygonVertexListWithClip` (`glide::gu::clip`), with `grDrawLine` and `grLfbLock` writes for its sights and panels: 678,040 triangles by 228 s, from the commander's station at 203 s through the chase view | `[W32]` `GLIDE2X._guDrawPolygonVertexListWithClip` lines; `video.voodoo.triangles` | yes |
| Built-in GLIDE3X.DLL | NBA Live 2000, `fixtures/nba-live-2000/opening.plan.json`, Voodoo3, 250000 (`c7ec70f92`) | 3,100,949 triangles between 276.84 and 288.84 s (79.84 to 91.84 s after the arena's first picture), from the jump ball into the first possession, including calls to `grAADrawTriangle` | `[W32]` GLIDE3X lines; `video.voodoo.triangles` | yes |
| | Oni through 3dfx's Voodoo2 OpenGL driver (`3dfxVGL.dll` as `opengl32.dll`) to 210 s (#554) | Glide 3 called by 3dfx's OpenGL driver: 1,082,951 triangles by 210 s | as above | yes |
| | Test Drive: Off-Road 3 `fixtures/test-drive-off-road-3/glide-race.plan.json`, 150000 | Glide 3 called by the game's renderer, SurRender's `srDD_Glide3x.dll`: 2,099,772 triangles by 84 s | `[W32]` GLIDE3X lines; `video.voodoo.triangles` | yes |
| | NHL 2000, `fixtures/nhl-2000/opening.plan.json`, Voodoo3, 100000 (`f60ed916b`) | lighter than NBA Live 2000: 1,304,323 triangles from 119.93 to 131.93 s of the Buffalo at Dallas exhibition; it writes whole 640x480 screens with `grLfbWriteRegion` (7,680,000 fewer bus writes by 131.93 s with #3731) | `[W32]` GLIDE3X lines; `video.voodoo.triangles` | yes |
| | Die Hard Trilogy 2, `fixtures/die-hard-trilogy-2/intro.plan.json`, Voodoo3, 200000 (#4158) | the only Glide 3 program found that calls `grVertexLayout` before `grSstWinOpen`: 1,345,393 triangles by 345 s through the intro film, the menu and its attract films, all with `grDrawTriangle` | `[W32]` GLIDE3X lines; `video.voodoo.triangles` | yes |
| Voodoo2 2D blitter | Prince of Persia 3D, Direct3D through 3dfx's Voodoo2 driver, `svga_s3virge` with a Voodoo2, to the menu at 128.5 s (#2122) | 5 screen-to-screen copies | a log line in `blt_mirror_rect` or at every blitter command (probe build) | the blitter yes; the OpenGL recording no |
| Voodoo OpenGL renderer | Rage of Mages (unwrapped), the river in mission 1, `voodoo_renderer=opengl`, `--hidden`, 450000 (#2274, #2255) | the desktop's 2D through `gpu_2d` | `/api/status` `video.voodoo.opengl`, `gpu_2d` (`direct_grants`, `pages_read_back`), `gpu_read_backs` | no |
| | Test Drive 4, a race, Voodoo2 and Voodoo3 (#848, #1169) | 438 barriers a frame on main, a read-back of two pixels every frame | as above | no |
| | GLQuake MiniGL, E1M1 (#1545) | 15,044 to 17,038 GPU read-backs on main | as above | no |
| | Biosys, the stream (#2255) | | as above | no |
| | Quake II 3.20, `+map demo1.dm2`, `vid_ref gl` through the built-in OPENGL32 on a Voodoo3, `cycles=auto`, default renderer (#2935) | 10.1 million triangles to 70 s; 46 to 60 fps with OpenGL, 34 to 60 with software | `/api/status` `video.voodoo.renderer`, `video.voodoo.triangles` | no |
| | Demolition Racer, a race through the Voodoo3 HAL at 800x600, `cycles=auto`, default renderer (#2935) | 2.9 million triangles and 484 GPU read-backs to 190 s. The weather is random and sets the load: clear 41 to 60 fps with OpenGL, 26 to 58 with software; heavy rain 11 to 23 with either | as above; `gpu_read_backs` | no |
| | Rage Rally `fixtures/rage-rally/goldstone-race.plan.json`, `game.conf` with its renderer set to `opengl`, hidden window, 150000 (#3105) | the window's OpenGL path at every frame, in a deterministic run too; 5,540,197 triangles to 70 s. The menu's triangles are all the GPU's (`gpu_only_jobs` equal to `triangles`, 135,934 to 20 s in a live run) | `/api/status` `video.voodoo.opengl`, `gpu_only_jobs` | yes, with `renderer=opengl` |
| | Redguard `fixtures/elder-scrolls-redguard/ship-fight.plan.json`, `game.conf` with its renderer set to `opengl`, hidden window, 300000 (#3105) | the add-on Voodoo's OpenGL path in the window at every frame, deterministic; 3,064,225 triangles to 110 s | `/api/status` `video.voodoo.opengl`, `video.voodoo.triangles` | yes, with `renderer=opengl` |
| | Star Trek Deep Space Nine: The Fallen's intro, `fixtures/star-trek-ds9-the-fallen/intro.plan.json`, `opengl.conf`, live at 150000 (#3105, #3128) | Direct3D on the Voodoo3 HAL at 1024x768x32, drawn through a 16-bit shadow that is loaded and stored on the GPU (`Command::Load`, `Convert::WidenChanged`); 2,574,587 GPU-only jobs and no read-backs to 99 s at `cycles=max` | `/api/status` `gpu_only_jobs`, `gpu_read_backs`, `gpu_2d.blits` | no |
| | Shipwreckers!, live, sailing in the first harbour, Voodoo3, `renderer=opengl` (#2999) | no depth buffer: auxBufferAddr and auxBufferStride left at 0, and a buffer cleared with colBufferStride 0 before it draws there 640 pixels a row. On main no job went to the renderer alone | `/api/status` `video.voodoo.triangles`, `gpu_only_jobs`, `gpu_read_backs` | no |
| | MageSlayer, live, the demos in `D3D 640x480x16`, Voodoo3, `renderer=opengl` (#2999) | the Direct3D HAL with a depth buffer, swapping between two buffers: 416,214 triangles and 417,408 `gpu_only_jobs` on main | as above | no |
| | Streets of SimCity `fixtures/streets-of-simcity/drive.plan.json`, setup `voodoo3gl`, 150000 (#3305) | the dashboard: writes to the linear frame buffer through the pixel pipeline that read no buffer (no depth test, no blending), one pixel a write through built-in Glide's `grLfbWriteRegion`, between the triangles of every frame; on main a whole read-back of the colour and depth buffers before each run of them | `/api/status` `video.voodoo.gpu_read_backs` | yes, with `renderer=opengl` |
| | Sub Culture (`SC3DFX.EXE`, 1.16), from power-on: Esc at 15 and 19 s, NEW GAME at 22 s, the first mission from 25 s; Voodoo3, `renderer=opengl`, 150000 (#3305) | writes to the linear frame buffer through the pixel pipeline that read the colour and depth buffers, in the Criterion logo, the menus and every frame of the game: on main 180 whole read-backs a second in the game, 2,888 (1.17 million rows) by 36 s in a live run | `/api/status` `video.voodoo.gpu_read_backs`, `gpu_partial_reads`, `gpu_read_rows` | yes, with `renderer=opengl` |
| Banshee and Voodoo3 2D engine | Glover on a Windows 98 SE image with 3dfx's Voodoo3 driver 4.11.01.1151, 50000; Moto Racer on a Windows 95 OSR2.5 image with the Voodoo3 driver, 60000 (#2268) | the desktop's and the launch's copies | `/api/status` `video.voodoo.banshee.plain_copy_pixels` | yes |
| Banshee and Voodoo3 scanout at 24 and 32 bits | Windows 98 SE with 3dfx's Voodoo3 driver 4.11.01.1151 at 640x480 True Color (#2231) | `vidProcCfg` `080C0081` | `/api/status` `video.name`, the Banshee's `vidProcCfg` | yes |
| | Max Payne `intro-menu` on `machine=svga_voodoo3` (#1263, #2231) | asks for 640x480x32: `vidProcCfg` `000C0001` and a gamma ramp | as above | yes |
| Voodoo3 Direct3D HAL (the built-in Windows) | Project IGI `m1-play-800.plan.json`, 150000 | the heaviest HAL load in vertices a second: about 4,800 draws and 3.7 million vertices a second (#2085), where F1 Championship Season 2000 makes more draw calls a second, of a few vertices each; the only program on the extents path, about 6,500 draws a second (#2378); sparse indexed draws; vertex fog, lighting | `/api/status` `video.voodoo.triangles`; `--trace-3d` counts of draws and render states | yes |
| | Giants, first mission's beach; `fixtures/giants-citizen-kabuto/beach-inland.plan.json` (setup `voodoo3`, 150000) plays there | the plan: 60,359,093 triangles up to 284 s (`video.voodoo`), drawn in software, loading and menus included (405c7409). Its results don't show that the HAL drew them: check with `--trace-3d`. Earlier work, without the plan (its build and setup aren't given here): 1.36 million draws in a trace; table fog on 221,372; DESTCOLOR/SRCCOLOR blends | as above | yes |
| | Omikron, Kay'l's dialogue: `fixtures/omikron/alley.plan.json`, setup `voodoo3`, 150000, from `kayl` (+45 s) | a `DDBLT_DEPTHFILL` every frame; 33,539 to 44,468 triangles in the window (#835) | as above | yes |
| | Stratosphere, the build mode and flying | the most draw calls traced: 8.2 million (Direct3D 2 and execute buffers), table fog on all. `fixtures/stratosphere/flying.plan.json` (150000) sets the game's 3D Driver to Primary 3D, the HAL; with its default, Software, `video.voodoo.triangles` stays 0. The plan: 4,178,603 triangles to `menu`+95 s (3ce399dde) | as above | yes |
| | Caesars Palace 2000, `fixtures/caesars-palace-2000/menu.plan.json` and `demo.plan.json`, setup `voodoo3`, 150000 | The HAL draws textured, pretransformed vertices with `TEXTUREPERSPECTIVE` off. Check the lettering of the choices and the instruction over Blackjack (#4849). Beetle Crazy Cup's U-Rock race turns the state on. | `[W32]` `IDirect3DDevice2_SetRenderState` with state 4 and value 0 or 1, `IDirect3DDevice3_SetTexture`, `DrawPrimitive` and `video.voodoo.triangles` | yes |
| | Stratosphere, `fixtures/stratosphere/flying.plan.json`, setup `voodoo3`, 150000 | The execute buffers draw the ship and its build preview with affine texturing. 287,208 textured XYZRHW draws with perspective off (#4849). | `--trace-3d` counts, `draw v1` with `perspective=0`, `s0 tex=1` and `SELECTARG1(TEXTURE,DIFFUSE)` on the same line | yes |
| | G-Police, `fixtures/g-police/mission1.plan.json`, setup `voodoo3`, 150000 | The execute buffers draw with perspective on. The mission does not test affine sampling (#4849). | `--trace-3d` counts, all 3,844,441 `draw v1` entries have `perspective=1` | yes |
| | Beetle Crazy Cup `urock-race.plan.json` | 6,226,418 triangles to 90 s; palettized (P8) textures, as in MageSlayer; ZFUNC GREATER | as above | yes |
| | F1 Championship Season 2000 `fixtures/f1-championship-season-2000/quick-race.plan.json`, 150000 | `IDirect3DDevice3::DrawPrimitive` (from `IDirect3D3_CreateDevice`; the log names the slot that Device3 shares with Device2 `IDirect3DDevice2_DrawPrimitive`) of transformed vertices (`XYZRHW`, FVF 2C4h in the calls the log gives in full) at 640x480x16 with DirectX 6 texture stages (`IDirect3DDevice3_SetTexture` and `SetTextureStageState` in the log), and texture loads (`IDirect3DTexture_Load` in the log): 2,083,952 triangles from `race`+14 s to `race`+36 s, about 4,500 a frame, with the field in view, and 1,098 `Load` calls by `race`+36 s (5a8e4794). #4512 tracks its speed on the Voodoo3 | `[W32]` counts of `DDRAW.IDirect3DDevice2_DrawPrimitive` and `IDirect3DTexture_Load`; `video.voodoo.triangles` | yes |
| | Lemmings Revolution `level.plan.json` (setup `voodoo3`, 150000) | the only program known to draw P8 textures with a DDPCAPS_ALPHA palette: its sprite sheets, under D3DTBLEND_MODULATE and an alpha test GREATER 239 (#4074). Beetle Crazy Cup's P8 palettes have no alpha: its race draws the same on main and with #4074's fix | `[W32]` `DDRAW.IDirectDraw_CreatePalette` with flags 404h; `--trace-3d` `SetTexture(0,P8)` | yes |
| | Final Fantasy VIII `infirmary.plan.json` (setup `voodoo3`, 150000): the title menu and the infirmary's dialog choice (#4138) | the only program known to draw a keyed texture whose alpha has steps between clear and opaque: its hand cursor, P8 with a DDPCAPS_ALPHA palette of alpha 0x7F, under COLORKEYENABLE. It is in video memory, so since #4141 it is sampled in place through the 6-6-6-6 palette, keyed by that palette's alpha (the first log line); every FF8 texture's palette has such alpha and changes each frame, which on main had them copied again each frame (the second). Lemmings Revolution's level, Shipwreckers!' harbour, MageSlayer's demos, Beetle Crazy Cup's race, G-Police's mission 1 and Outlaw Racers' rain race make no such copy (#4139) | `[W32] DDRAW: Direct3D HAL: surface N, keyed, sampled in place through the 6-6-6-6 palette, keyed by its alpha`; before #4141, `[W32] DDRAW: Direct3D HAL: surface N, keyed, with alpha between clear and opaque, copied as 4444` | yes |
| | Stratosphere `flying.plan.json` (setup `voodoo3`, 150000) | the legacy TEXTUREMAPBLEND MODULATE and MODULATEALPHA, with SRCALPHA blends under MODULATEALPHA, through IDirect3DDevice and Device2: its MODULATE draws reach the HALs' choice of the texture's or the vertex's alpha with RGB textures, and draw the same with #4074's fix (#4077) | `--trace-3d` `TEXTUREMAPBLEND` | yes |
| | MageSlayer `fixtures/mageslayer/demos.plan.json`, 200000 | execute buffers (Direct3D 1): 42,928 `Execute` calls to 76 s, and 1,195,478 triangles (42aaf952); every texture surface is P8 (`/api/win32/ddraw`). Alpha test and blending only in a `--trace-3d` file of a play session. Its README has the calls to count | as above | yes |
| | Star Wars: X-Wing Alliance `fixtures/x-wing-alliance/cargo-approach.plan.json`, 150000 (#3583) | Direct3D 1 execute buffers in the hardware cockpit, 1,710,339 triangles from 85 to 115 s (`538efeea8`) | `[W32]` `IDirect3DDevice_Execute`; `/api/status` `video.voodoo.triangles` | yes |
| | Rage Rally `goldstone-race.plan.json` | 5,669,465 triangles to 70 s; the only program besides Project IGI that grows the texture heap (#2370); compresses into DXT | as above | yes |
| | Demolition Racer `race-a68d9c59.plan.json` | 1.12 million draws in a race trace, table fog on 1,025,017; mipmap levels through `SetSurfaceDesc` (#2206) | as above | yes |
| | Panzer Commander `fixtures/panzer-commander/training.plan.json` (setup `voodoo3` or `toadforce`), 150000 (#4398) | the only program known to build its mipmaps itself: 30 `AddAttachedSurface` calls between P8 mipmap surfaces in system memory, then 18 `IDirect3DTexture2::Load` calls into complex mipmaps in video memory; `IDirect3DDevice2` with TEXTUREMIN MIPLINEAR | `[W32]` `DDRAW.Surface_AddAttachedSurface`; `--trace-3d` | yes |
| | Outlaw Racers `rain-race.plan.json` | execute buffers (Direct3D 1); the only program that blends with SRCBLEND SRCCOLOR or INVSRCCOLOR, of 148 `--trace-3d` count files (#2212); 2,203 draws | as above | yes |
| | Shipwreckers! `fixtures/shipwreckers/harbour.plan.json`, 150000 | execute buffers (Direct3D 1) with flat shading: in a `--trace-3d` file of a play session, `SHADEMODE` set to `FLAT` 4,121,245 times and to `GOURAUD` 552,787 times, `COLORKEYENABLE` set to 1 1,028,513 times, `ONE`/`ONE` blends, no Z buffer. The plan: 3,606 `Execute` calls and 948,629 triangles to `menu`+30 s (a228473d). Its README has the calls to count | as above | yes |
| | G-Police `fixtures/g-police/mission1.plan.json`, 200000 | the most execute-buffer triangles a second found: about 137,000 a second in flight, pre-transformed (`XYZRHW`) through `draw_processed`, from about 400 `Execute` calls a second; 1,892,241 to 7,365,756 triangles from 110 to 150 s (b469c77ba), about six times MageSlayer's triangle rate. MageSlayer makes more `Execute` calls a second (42,928 to 76 s), and Stratosphere's `fixtures/stratosphere/flying.plan.json` more still (150,520 by `menu`+95 s, 3ce399dde), so Stratosphere is the execute-buffer load for a cost paid per call, and F1 Championship Season 2000's `DrawPrimitive` calls the heaviest of all (the row for `d3d::pipeline::draw`). In a `--trace-3d` file of the same input, `SHADEMODE` `GOURAUD` 62,706 times and `FLAT` 60,463 times, and `TEXTUREHANDLE` changed for nearly every draw (about a million times to 125 s); no Z buffer. Its README has the calls to count | as above | yes |
| | Execute-buffer load a second, live at 150000 with `--trace-3d`, Voodoo3 (#3184) | MageSlayer's demos about 280 triangles a frame (about 22,000 a second); Shipwreckers! sailing about 608 a frame (about 29,000 a second); Outlaw Racers' race about 350 a frame. None found draws much more through execute buffers than MageSlayer | `video.voodoo.triangles`; `DDRAW.IDirect3DDevice_Execute` and `draw v1` in the `--trace-3d` counts | live only |
| | Not execute buffers: War of the Worlds (its battles too: DirectDraw and its own renderer, no Direct3D), Dark Omen, Motocross Madness (`IDirect3DDevice2` `DrawPrimitive`), Interstate '76 (its software renderer); Stratosphere mostly `DrawPrimitive` (Direct3D 2) with a smaller share of execute buffers (#3184); on the HAL its flying plan calls `IDirect3DDevice2_DrawIndexedPrimitive` and no `DrawPrimitive` | | `--trace-3d` counts | |
| | Leadfoot `d3d-race.plan.json` | `IDirect3DDevice2`; 20,000 to 80,000 draws a trace | as above | yes |
| | Sub Culture `SCD3D.EXE` (#283) | `IDirect3DDevice2::DrawPrimitive`, 2.0 to 2.7 million triangles a run; no plan yet | as above | yes |
| | Adrenix `ADRENIXD.EXE`, the start of mission 1, 150000 (#923, #1345) | keyed blits and GDI's HUD onto the back buffer behind its 3D | as above | yes |
| | Unreal's D3D flyby, G-Police mission 1, Dark Omen's first battle (#2067) | DirectDraw flips through the desktop's start address | as above | yes |
| | Giants `fixtures/giants-citizen-kabuto/beach-inland.plan.json` (setup `voodoo3`); Project IGI `m1-play-800` (Voodoo3), 150000; Zanzarah `first-room-play` with `machine=svga_voodoo3`, 112500 (#2421) | ZBIAS: of 124 `--trace-3d` count files only these three set one. Giants: ZBIAS 2, with a W buffer and table fog (171,671 draws to 311 s in a live run with the Voodoo OpenGL renderer, past the plan's last stop at 284 s). Project IGI: ZBIAS 3, vertex fog (2,866,205 draws to 215 s). Zanzarah: ZBIAS 16, Z buffer (2,817 draws to 165 s) | `--trace-3d` counts with `zbias=` | the software renderer yes; the OpenGL renderer no |
| OPENGL32 on a 3dfx card | Soldier of Fortune `sof-v3.conf`, the New York cut scene (Voodoo3) | a Quake II engine game through the HAL and `glide::api` | `/api/win32/ddraw` `gl_draws`; `video.voodoo.triangles` | yes |
| | GLQuake with the built-in OPENGL32 (`quake-gl.conf`), Voodoo2 (#1527) | | as above | yes |
| | Quake II 3.20 `fixtures/quake-ii/demo1.plan.json` from #2917 (Voodoo3, software renderer) (#2901) | every `wglSwapBuffers` a window's copy to the desktop in the card's memory: 5,091 by 90 s | `video.voodoo` `card_copies` | yes |
| | Alice `garden1` with `machine=svga_voodoo3` and the software renderer, 100000 (#2901) | the same copy: 1,619 by 120 s | as above | yes |
| | GLQuake `fixtures/glquake/timedemo.plan.json` with `machine=svga_voodoo3` and the software renderer, 100000 (#2901) | the same copy: 1,538 by 30 s | as above | yes |
| PowerVR PCX1 and PCX2 | Tomb Raider's PCX1 build (`TOMBPCX1.EXE`, `powervr=pcx1`) and Unfinished Business for the PCX2 (`TUBPCX2.EXE`), the same plan to 80 s (#2128) | the only PowerVR programs; no fixture folder | `/api/status` `video.powervr.renders` | yes |
| Direct3D's device list: IDirect3D's `FindDevice`, IDirect3D3's `EnumZBufferFormats` and `CreateDevice` (`ddraw::d3d::direct3d`) | Beetle Crazy Cup on `svga_voodoo3`, through the intro to the main menu (#2863) | calls `FindDevice`, then IDirect3D3's `EnumZBufferFormats` and `CreateDevice` for the HAL | `--trace-3d` | yes |
| Direct3D 6 HAL device caps (`ddraw::d3d::caps`) | Beetle Crazy Cup `fixtures/beetle-crazy-cup/urock-race.plan.json`, 150000 (#3582) | 273 successful HAL device `GetCaps` calls by 150 s on main (`f60ed916b`); the caller sets both descriptor sizes to 252 bytes | `--trace-3d` HAL `IDirect3D3_CreateDevice` and `IDirect3DDevice_GetCaps` | yes |
| The Direct3D pipeline's clipper, a crossing cut from the vertex outside the plane (`d3d::pipeline::clip_polygon`) | Quake II 3.20 `fixtures/quake-ii/demo1.plan.json` (setup `voodoo3`), stops every 200 ms from 20 to 78 s (#3112) | OPENGL32 on the Voodoo3: 60,000 such crossings by 40 s, and the damage flash, a quad far past the guard band | a probe build's count of the crossings | yes |
| | Giants `fixtures/giants-citizen-kabuto/beach-inland.plan.json` (setup `voodoo3`); GLQuake 0.95 `fixtures/glquake/timedemo.plan.json` with a `voodoo3` setup (#3112) | Giants: Direct3D 7 on the Voodoo3 HAL, 420,000 such crossings by 284 s, mostly the ground near the player; GLQuake: more than 16,000 by 60 s | as above | yes |
| The Direct3D pipeline's draw (`d3d::pipeline::draw`), a cost paid per draw call | F1 Championship Season 2000 `fixtures/f1-championship-season-2000/quick-race.plan.json`, 150000 | the most draw calls a second found: 43,000 to 55,000 `IDirect3DDevice2_DrawPrimitive` calls a second in the race on the Voodoo3 HAL, by the log's counts for each second, more than twice Stratosphere's; 1,841,060 by `race`+36 s (5a8e4794) | `[W32]` counts of `DrawPrimitive` | yes |
| | Stratosphere `fixtures/stratosphere/flying.plan.json`, 150000 (#3226) | more draw calls a second than G-Police, MageSlayer or Shipwreckers!: more than 20,000 in the mission, on the Voodoo3 HAL. 1,201,168 `IDirect3DDevice2_DrawIndexedPrimitive` and 150,520 `IDirect3DDevice_Execute` calls by `menu`+95 s (3ce399dde). The indexed draws that the log gives in full have more indices than vertices | `[W32]` counts of `DrawIndexedPrimitive` and `Execute` | yes |
| | Shipwreckers! `fixtures/shipwreckers/harbour.plan.json`, 150000 (#3226) | execute buffers on the Voodoo3 HAL: 3,367 `Execute` calls and 878,351 triangles by `menu`+30 s (3ce399dde) | `[W32]` `Execute` counts; `video.voodoo.triangles` | yes |

Doesn't reach:

- The VGA's pixel panning: The Jungle Book (1995) scrolls its first
  level with no write of the panning or the Start Address, and Jill of
  the Jungle (1992) flips pages by the Start Address with no panning
  (#3132, probe build, deterministic runs at 30000 and 20000).
- Built-in GLIDE2X and GLIDE3X: Redguard (`RGFX.EXE`), Screamer 2
  (`S2_3DFX.EXE`) and Lands of Lore 2 (`LOLG.EXE`), DOS programs that
  load their own `GLIDE2X.OVL`. Myth II on the ToadForce, whose
  `LoadLibrary("glide2x.dll")` fails without a 3dfx card. Moto Racer on
  the built-in Windows runs its Direct3D build. Phoenix imports
  `glide3x.dll` but draws through `DIRECTX.DLL` (#2091). Every program
  on the ToadForce.
- Voodoo texture setup: Redguard `ship-fight`, Rage Rally
  `goldstone-race`, Demolition Racer `race-a68d9c59` set neither
  multibase nor trilinear (#2294).
- The Voodoo workers' meetings and whole jobs, apart from texture bytes:
  none in Beetle Crazy Cup `urock-race` from 84 to 150 s, Rage Rally
  `goldstone-race` from 58 to 68 s and Redguard `ship-fight` from 80 to
  110 s (#2491, probe build, one run of each).
- Voodoo2 2D blitter: Test Drive 4 and Incoming make no screen-to-screen
  copies or fills. Moto Racer (GOG) makes SGRAM fills only (which Glide
  ran isn't recorded). Lands of Lore 2 (DOS) drew no triangles on a
  Voodoo2 before #2115 (#2122).
- Voodoo OpenGL renderer: the start of CyberStorm 2's mission 1 makes
  no accesses to the card's memory (#2255). Lands of Lore 2, Myth, Alice
  and Oni show 0 read-backs and 0 catch-ups in #571's scenes.
  Demolition Racer's race, GLQuake's MiniGL attract, the Hardcore 4x4
  race, Rage Rally `goldstone-race` and Test Drive 4's menu make no
  writes through the pixel pipeline that read back (#3305).
- Voodoo3 scanout at 24 and 32 bits: Leadfoot `d3d-race`, Rage Rally,
  Beetle Crazy Cup, Demolition Racer, MDK2 and Black & White on a
  Voodoo3 run on a 16-bit desktop (#2231).
- Voodoo3 HAL extents path: Rage Rally, Beetle Crazy Cup, Leadfoot
  `d3d-race`, Outlaw Racers (#2378, probe build).
- Direct3D's device list: Actua Soccer 2 (`FOOTWIN.EXE`) lists the
  devices through IDirect3D and makes them through IDirect3D2, with
  neither `FindDevice` nor IDirect3D3 (#2863). Demolition Racer
  `fixtures/demolition-racer/race-a68d9c59.plan.json` enumerates
  through `IDirect3D7_EnumDevices` on Voodoo3 (#3447).
- The Direct3D pipeline's clipper, a crossing cut from the vertex
  outside the plane: MageSlayer `demos` and Shipwreckers! `harbour`
  (#3112, probe build).

## ToadForce

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| Direct3D through the ToadForce, software renderer | Project IGI `m1-play-tf.plan.json` | 3,306,112 draws and 39,614,182 primitives over the plan | `/api/status` `video.toadforce.commands` (`draws`, `transformed`, `primitives`) and `renderer` `software` | yes |
| | Black & White `prologue` (#2259, #2247) | 1,947,054 draws, 19,789,735 primitives | as above | yes |
| | MDK2 `demo` | 5,931,511 primitives, through OPENGL32 | as above | yes |
| | Soldier of Fortune II `opening-cutscenes.plan.json` | OPENGL32 cut scenes; SDL's dummy video driver, so drawn in software | as above | yes |
| | Nocturne `volume1-hq` | 1,270,063 primitives, 32-bit (A8R8G8B8) textures, depth fills | as above | yes |
| | Max Payne `intro-menu` | Direct3D 8; light: 109,560 primitives | as above | yes |
| Direct3D 8 and 9 device calls (`src/win32/d3d8`) | The Sims 2 Body Shop `fixtures/the-sims-2-body-shop/build-sims.plan.json` (#2928) | Direct3D 9, tens of thousands of device calls a second: 2,516,755 draws by 640 s | `video.toadforce.commands` (`draws`) | yes |
| | Max Payne, the intro to the main menu, 100000 cycles (#2962) | Direct3D 8: `Device8_SetTexture` and draws, 4,656 draws to 70 s | as above | yes |
| | The Art of Magic `fixtures/the-art-of-magic/intro.plan.json`, 150000 cycles (#3447) | Direct3D 8: 1,352 XYZRHW `DrawPrimitiveUP` calls to 70 s; no `ProcessVertices` | `--trace-3d` vertex formats and collapsed Win32 call counts | yes |
| | Zanzarah `first-room-play` | doesn't reach it: draws through Direct3D 7 (`IDirect3D7_CreateDevice`) | | |
| The ToadForce's OpenGL renderer, common path | Soldier of Fortune II, the start of Colombia 1's helicopter ride, Prague 2's alley, the start of Prague 1's cut scene (`cycles=max`) | 47.6 fps in the ride (#2365), below the cap | `/api/status` `video.toadforce.renderer` `OpenGL`, `host.counts` (`batches`, `runs`, `transformed_runs`, `flushes`), `host.read_backs` | GL env |
| | Soldier of Fortune, at the station, by an enemy and by a body | a Quake II engine game, 40 to 60 fps in play | as above | GL env |
| | Black & White `prologue`, 150000; MDK2 `demo`, 100000 (to 185 s); Nocturne `volume1-hq`, 150000 (to 215 s) (#2259, #2346) | the loads above, in the software renderer's rows: don't compare their `primitives` with these rows' | as above | GL env |
| | Giants `fixtures/giants-citizen-kabuto/beach-inland.plan.json` (setup `toadforce`), 150000 | 2,388,262 draws, 8,256 flips and 94,144,487 primitives up to 284 s (`video.toadforce.commands`), loading and menus included (405c7409) | as above | GL env |
| | Myth III `yursgrad-play`, Myth II `willow-creek-play` and Zanzarah `first-room-play`, 112500 (#2247, #2346) | | as above | GL env |
| | Evil Islands, the first island | vertex fog, DXT textures through `Load`; 26 to 28 fps at `cycles=auto` (#1208) | as above | GL env |
| | Oni, the training and the fight in the warehouse | OPENGL32, 1.6 to 3.0 million draws a trace | as above | GL env |
| | Max Payne `intro-menu`, 150000 (25 shots to 70 s) | light | as above | GL env |
| | American McGee's Alice `fixtures/american-mcgees-alice/garden1.plan.json`, 100000 | 160,816 draws, 6,021,242 primitives and 2,190 blits up to 165 s from power-on (`video.toadforce.commands`, 405c7409), the opening sequence included | as above | GL env |
| | GLQuake 0.95 `fixtures/glquake/timedemo.plan.json`, 100000 | 30,525 draws, 1,476,468 primitives and 923 blits up to 20 s from power-on (`video.toadforce.commands`, 405c7409); through the built-in OPENGL32. The demo is over between 20 and 22 s, so don't count its load past 20 s | as above | GL env |
| The ToadForce's OpenGL renderer in the libretro core (#2656) | Star Trek Deep Space Nine: The Fallen's intro at 1280x1024x32 (`renderer=opengl`); Project IGI's main menu (the hardware cursor on the GPU's picture); GLQuake 0.95 `timedemo demo1`, built-in OPENGL32 | Direct3D at the highest mode, a cursor over the card's picture, OpenGL; GLQuake with 3dfx's MiniGL on a Voodoo2 and `renderer=opengl` reaches the core's Voodoo picture on the same context | RetroArch's log: `[TOADFORCE] OpenGL draws the card's triangles` | no |
| The Voodoo3's OpenGL renderer in the libretro core (#3105) | Star Trek Deep Space Nine: The Fallen's intro on `svga_voodoo3`, `renderer=opengl`, `voodoo_scale=2`, RetroArch's glcore driver | `CardsGl` on the frontend's context; the picture grows to 2048x1536 as the game starts, and RetroArch makes its context again (`SET_SYSTEM_AV_INFO`) | RetroArch's log: `[3DFX] Setting up the OpenGL renderer`, `[3DFX] the OpenGL renderer let go of the card` | no |
| ToadForce texture stages and blends | Giants, scene not known; `fixtures/giants-citizen-kabuto/beach-inland.plan.json` isn't shown to reach either mode | earlier work (its build and setup aren't given here): the only stage-1 BLENDFACTORALPHA and MODULATE2X | `--trace-3d` counts | GL env |
| | Jane's Attack Squadron `fixtures/attack-squadron/takeoff.plan.json`, 100000 (#3599) | Direct3D 2 with `ALPHABLENDENABLE` set to 2 or 3; 163,560 card draws and 518,303 primitives between 65 s and 83 s (`b5290d4bf`) | `[W32]` `IDirect3DDevice2_SetRenderState`; `/api/status` `video.toadforce.commands` | GL env |
| | No One Lives Forever to its main menu | the only stage-1 ADDSIGNED (1.8 million draws); DESTCOLOR/SRCCOLOR on 2.2 million | as above | GL env |
| | Zanzarah `first-room-play` | the only bump-map formats (V8U8, L6V5U5, X8L8V8U8); ZERO/INVSRCCOLOR | as above | GL env |
| | Silent Hunter II `fixtures/silent-hunter-ii/sea.plan.json`, 150000 (#3784) | `BUMPENVMAP` on stage 0 with a V8U8 texture under a linear filter whose offsets change sign: the sea, on the bridge and behind the results screen | as above | GL env |
| | Myth II `willow-creek-play` | the only premultiplied alpha (ONE/INVSRCALPHA, 10.3 million draws) | as above | GL env |
| ToadForce: draws the card transforms with its own depth (#2247, open: not on main until it merges) | Zanzarah `first-room-play` (#2247) | 720 biased draws | `host.counts.card_depth_runs` (added by #2247) | GL env |
| ToadForce depth fills | Nocturne `volume1-hq` (#2066) | DDBLT_DEPTHFILL, 12 fills by 215 s | `video.toadforce.commands.fill` | GL env |
| | Zanzarah's intro | 963 fills | as above | GL env |
| OPENGL32 | MDK2 `demo` (ToadForce) | the most OpenGL calls: 80 to 108 million in a trace; 50 fps | `/api/win32/ddraw` `gl_draws` (`card`, `refused`, and the processor's by reason); `--trace-3d` | GL env |
| | Soldier of Fortune II, Gold 1.03 (the start of Colombia 1's helicopter ride, `opening-cutscenes.plan.json`) | arrays: 22,000 draws and 2 million vertices a second through `glLockArraysEXT` and `glDrawElements` (#2374); texture names (#1852) | as above | GL env |
| | Myth III 1.3.1 on the ToadForce, from power-on into Defense of Yursgrad (#2374) | arrays, from `glDrawElements` and `glDrawArrays`: 18,646 of the first 57,000 draws, by 130 s, with 4.5 million vertices; the only one found to queue primitives of several kinds together | a probe build's count of draws from arrays | GL env |
| | American McGee's Alice on the ToadForce, `garden1` from power-on (#2374); `fixtures/american-mcgees-alice/garden1.plan.json` isn't shown to draw from arrays | arrays: 138,951 of 141,000 draws counted (56b960b0 and f90306fb; deterministic, OpenGL renderer, temporary counters) | as above | GL env |
| | Soldier of Fortune, Platinum 1.07f (the station) | immediate mode: mostly `glBegin`/`glEnd` (#2374); `glGenTextures` names (#1850) | as above | GL env |
| | Oni (ToadForce), Myth II's OpenGL renderer | 16 million calls a trace; Myth: The Fallen Lords on the ToadForce 76.8 million | as above | GL env |
| | Myth: The Fallen Lords 1.5 on the ToadForce, `fixtures/myth-the-fallen-lords/crows-bridge.plan.json` | Crow's Bridge from power-on: 472,027 transformed draws and 1,008 presents in the 40 s from 110 s after the campaign map (585597ae); arrays: 769,773 `glDrawArrays` calls in the run against about 2,500 `glBegin`/`glVertex`/`glEnd` (the log's collapsed counts), `glTexSubImage2D` uploads | as above; the counts here are `video.toadforce.commands.draws` and `activity.presents` | GL env |
| | GLQuake with the built-in OPENGL32 on a Voodoo2 (#1527) | | as above | yes |
| The ToadForce Direct3D HAL's palettized textures: `P8` sampled in place through a palette block (`hal::toadforce::paletted`), or copied | Final Fantasy VIII `fixtures/final-fantasy-8/infirmary-toadforce.plan.json`, setup `toadforce`, 150000 (#940) | the most copies of palettized textures: on main 363,239 copies of 95,220,531,200 bytes by `menu`+282 s, about 4,500 a second in the infirmary; keyed by one entry | `/api/win32/ddraw` `copies` (`made`, `bytes`, `palettes`) | yes |
| | MageSlayer `demos.plan.json`, setup `toadforce`, 200000 (#940) | every texture surface is P8, 600 in video memory: 335 palettes to 76 s (390 copies on main) | as above | yes |
| | Outlaw Racers `rain-race.plan.json`, setup `toadforce` (#940) | P8 in video memory through execute buffers: 28 palettes (28 copies on main) | as above | yes |
| The ToadForce's identity: GL_RENDERER (`gl_names`) and the PCI configuration space | GLQuake 0.95 `fixtures/glquake/timedemo.plan.json`, 100000, and Oni `fixtures/oni/training.plan.json`, 200000, setup `toadforce` (#4134) | each reads GL_RENDERER once at startup, and GLQuake prints it in its console; no program found reads the configuration space, which the unit tests cover | `[W32]` `OPENGL32.glGetString(00001F01)` | yes |

Doesn't reach:

- Card-transformed depth (#2247): Nocturne, Myth II, Black & White, Max
  Payne, MDK2 have no such draws.
- The ToadForce's OpenGL renderer: SoF2's `opening-cutscenes.plan.json`,
  whose setup has no window (`host.counts` null).
- OPENGL32's draws from arrays (#2374): none counted in MDK2's `demo`,
  GLQuake 0.95's `timedemo demo1` on the ToadForce, and Oni's training
  and fight in the warehouse.
- OPENGL32: Myth II 1.8.5's `willow-creek-play` makes no draws through
  it (#2374).
- Palettized textures sampled in place (#940): Beetle Crazy Cup's
  `urock-race` and Lemmings Revolution's `level` (setup `toadforce`)
  have their 8-bit textures copied, not sampled in place, and
  Shipwreckers!' `harbour` and G-Police's `mission1` have none.
- GL_RENDERER (#4134): MDK2's `demo` has no `glGetString` call in its
  `[W32]` log, and No One Lives Forever's `menu-1600` draws through
  Direct3D 7.

## DirectDraw and Direct3D

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| Display mode queried with a short descriptor | Kawasaki Jet Ski Watercraft, `fixtures/kawasaki-jet-ski/d3d-race.plan.json`, 60000 (#4336, #4339) | one `IDirectDraw4::GetDisplayMode` using a 108-byte buffer at startup; a successful query lets it reach Bermuda Depths | `[W32]` `IDirectDraw_GetDisplayMode` returns 0, then `IDirect3DDevice2_DrawPrimitive` and `Surface_Flip` | yes |
| CreateSurface and GetCaps | Black & White `prologue` (#2152) | 82 CreateSurface | `--trace-3d` and `[W32]` counts of `CreateSurface` | yes |
| | Beasts and Bumpkins, `svga_s3`, `windows_color_depth=8`, 200000 (#2134) | an 8-bit flip chain, 367 CreateSurface | as above | yes |
| | The Tone Rebellion, Biosys (#2134); Nocturne `volume1-hq` (13, #2152) | | as above | yes |
| A DirectDraw surface's GetDC: the DIB section and the format GDI draws in | Lemmings Revolution `fixtures/lemmings-revolution/continue.plan.json`, 150000 (#4056) | fills its 256x240 A4R4G4B4 textures, in system memory, through GetDC and converts them from 5-5-5 itself; the "Continue?" text shows the font's colors | `[W32]` `Surface_GetDC` on surfaces `/api/win32/ddraw` lists as A4R4G4B4 | yes |
| | Jane's F/A-18 `fixtures/janes-fa18/instant-action.plan.json`, 150000 (#4056) | 112 logged GetDC calls to 175 s, 2 of them on a 32x32 A4R4G4B4 surface, the rest 5-6-5 | as above | yes |
| Plain system-memory surfaces (`DDSCAPS_OFFSCREENPLAIN \| DDSCAPS_SYSTEMMEMORY`) | Magic and Mayhem `fixtures/magic-and-mayhem/installed/battle.plan.json`, 150000 (#2486) | reads 4 bytes at a time up to the last pixel of its 640x480 16-bit surface; main has a page fault at 005965F7 between 77.7 and 80.2 s | `/api/win32/ddraw` surface addresses; the `[W32]` line of an exception the program doesn't handle | yes |
| | Beasts and Bumpkins `fixtures/beasts-and-bumpkins/mission1.plan.json`, 200000 (#2486) | 598 surfaces with those caps, 34 of them asked for with exactly those caps | as above | yes |
| | Biosys `fixtures/biosys/game.plan.json`, 200000 (#2486) | 25 such surfaces, all asked for with exactly those caps; about 60 flips a second; first-write faults cut its fades' `REP MOVSD` rows | as above | yes |
| | The Tone Rebellion 1.31E `fixtures/the-tone-rebellion/islands.plan.json` and `menu.plan.json`, 100000 (#2486) | one 640x480 8-bit surface, asked for with exactly those caps, copied into by rows of 160 dwords with `REP MOVSD` | as above | yes |
| SetSurfaceDesc and Flip | Myth II 1.3 with Project Magma 1.8.5, `willow-creek-play.plan.json`, ToadForce GL env, 112500 (#2206) | 5840 `SetSurfaceDesc`, 739 `Flip` | `[W32]` trace of `Surface3_SetSurfaceDesc` and `Surface_Flip` | yes |
| | Demolition Racer `race-a68d9c59.plan.json` (#2206) | the only `SetSurfaceDesc` on mipmap levels | as above | yes |
| `GetVerticalBlankStatus` polling | Star Wars: X-Wing Alliance `fixtures/x-wing-alliance/cargo-approach.plan.json`, 150000 (#3583) | sustained polling at `00506BAE` and `00506BC6` in the hardware cockpit; 89,987,540 total Win32 calls from 85 to 115 s (`538efeea8`) | `[W32]` `IDirectDraw_GetVerticalBlankStatus` confirms coverage; `/api/stats` `win32_calls.calls` measures aggregate Win32 activity | yes |
| Direct3D 3 to 6 lighting without a material | Earthworm Jim 3D `fixtures/earthworm-jim-3d/dialogue.plan.json`, 150000 (#4548) | its rooms: `IDirect3DDevice3` DrawIndexedPrimitive of XYZ\|NORMAL\|RESERVED1\|DIFFUSE\|TEX2 vertices with lighting on and D3DLIGHTSTATE_MATERIAL at 0; `video.voodoo.triangles` 1,945,396 at `dialogue`+30 s (f4b315311) | `--trace-3d` draw lines (`lighting=1`, the FVF); the shots from `dialogue`+3 s | yes |
| Indexed draws | Project IGI `m1-play-800` (#2085) | 76,784 draws and 66 million vertices in 18 s; 4,275 sparse draws | probe or `--trace-3d` counts | yes |
| | Black & White's prologue on a Voodoo3 (#2085) | 43,361 sparse draws; no plan on this card yet | as above | yes |
| Depth fills on a Voodoo3 | Omikron's dialogue (#835) | `DDBLT_DEPTHFILL` every frame | `[W32]` `Surface_Blt` with the flag | yes |
| Blit time (Blt and BltFast take emulated time) | Streets of SimCity `fixtures/streets-of-simcity/menu.plan.json`, 150000 (#834) | the menu blits a keyed picture onto its 640x480 8-bit back buffer in system memory and the back buffer onto the primary in a loop with no wait: 141,777 of each a second on main, 157 with #834 | `[W32]` `Surface_Blt` counts a second | yes |
| | Biosys `fixtures/biosys/game.plan.json`, 200000 (#834) | in play about 61 `BltFast` and 62 `Blt` a second at 120 flips a second; it keeps up on both builds | `[W32]` `Surface_BltFast`, `Surface_Blt` and `Surface_Flip` counts | yes |
| A flip chain that the program attaches itself | Glover `fixtures/glover/title.plan.json`, 150000 (#4398) | makes a primary surface and a separate back buffer on `IDirectDraw`, attaches them with `AddAttachedSurface` and shows every frame with `Flip`: 1,177 flips in a 60 s live trace of the film and the title | `[W32]` `DDRAW.Surface_AddAttachedSurface`; `/api/status` `activity.flips` | yes |
| A depth buffer attached to a flipping back buffer | MageSlayer `fixtures/mageslayer/demos.plan.json`, 200000, and Demolition Racer `fixtures/demolition-racer/race-a68d9c59.plan.json`, 60000 (#4398) | one and two `AddAttachedSurface` calls that put a Z16 surface in video memory on a complex primary surface's back buffer, full screen; Demolition Racer also draws with complex mipmaps of five levels | `--trace-3d`, whose `AddAttachedSurface` lines name both surfaces | yes |
| Blits with a clipper | Stratosphere: Conquest of the Skies, the build mode and flying, 200000 (#2126) | 1260 and 550 clipped blits | `/api/win32/ddraw` (a surface with a clipper); `Surface_Blt` in the log | yes |
| Keyed blits and GDI onto a 3D back buffer | Adrenix, the start of mission 1, 150000 (#923, #1345) | two keyed `Surface_Blt` a frame, seven SRCCOPY blits of the HUD | `[W32]` `Surface_Blt`, GDI blits | yes |
| DXT surfaces | No One Lives Forever to its main menu, 200000 (#2154, #882) | character textures through the shared path, 397 Blt and BltFast; 92 failed BltFast on main before #882 | `[W32]` Blt and BltFast counts | yes |
| | Evil Islands GOG 1.06 main menu, ToadForce, 100000 (#1172) | DXT1 and DXT3 through `IDirect3DDevice7::Load` | `[W32]` Load | yes |
| | Rage Rally (#2154) | compression into DXT | `[W32]` Blt | yes |
| A windowed primary's palette through GDI | Bedlam's menu (#2118) | | `[W32]` `SetPalette` on the primary | yes (#2118's runs used wall-clock waits) |
| Direct3D Retained Mode root interfaces | LEGO Island `fixtures/lego-island/startup.plan.json`, 150000 (#4759) | The launcher starts ISLE.EXE, which requests IDirect3DRM2 and creates two frames | `[W32]` `D3DRM.Direct3DRMCreate`, `D3DRM.IUnknown_QueryInterface`, `D3DRM.D3DRM_CreateFrame` | yes |
| | Warhammer: Dark Omen `fixtures/warhammer-dark-omen/cpu-tutorial.plan.json`, 150000 (#4756) | Uses Direct3D immediate mode in the CPU tutorial | `[W32]` three calls to `DDRAW.IDirect3D2_CreateDevice`, no `D3DRM` calls | no |
| Direct3D's software devices (Ramp and RGB) drawing on the processor | Warhammer: Dark Omen `fixtures/warhammer-dark-omen/cpu-tutorial.plan.json`, 150000 (#3270) | the tutorial's battle on the Ramp device (CPU in Options), into a 16-bit target from 54 s | `[W32]` `IDirect3D2_CreateDevice` with `IID_IDirect3DRampDevice` | yes |
| | Actua Soccer 2 `fixtures/actua-soccer-2/d3d3-practice.plan.json`, 150000 (#3270) | a practice match at 640x400 on D3D 3, the RGB device, from 115 s | `[W32]` `IDirect3D2_CreateDevice` with `IID_IDirect3DRGBDevice` | yes |
| Exclusive mode losing and getting back the activation | Outpost 2, `fixtures/outpost-2/help.plan.json`, 150000 (#3223) | the main menu's Help opens the help viewer over the game in exclusive full-screen mode; the game is restored and sets its mode again | `[DDRAW] Window ... of exclusive mode` lines | yes |
| | Biosys `game.plan.json`, Beasts and Bumpkins `mission1.plan.json` (#3223) | exclusive full-screen DirectDraw whose window never loses the activation: messages pass DirectDraw's window procedure (177 and 79) | `[W32]` `DDRAW.DDrawWndProc` lines, and no `[DDRAW] Window` line | yes |
| DirectDraw's exclusive mode around Glide on a Banshee or Voodoo3 (`display::take`, `give_back`) | Test Drive 4 (`TD4_3DFX.EXE`) to its language menu, `svga_voodoo3`, 150000 (#3331) | keeps exclusive mode through its Glide scenes and sets its 8-bit menu mode and palette through the same object afterwards; `fixtures/test-drive-4/race.plan.json`, stop `language`, is a deterministic run to it | `[W32]` `GLIDE2X._grSstControl` and `DDRAW.IDirectDraw_SetDisplayMode` after it | no (a 75 s wall-clock run) |
| | Hardcore 4x4 `fixtures/hardcore-4x4/quit-fade.plan.json`, setup `game` (#3331) | ten Glide races quit back to the menus, each ending in `grSstWinClose`; its object has gone back to the normal level (8) before Glide, so no exclusive mode comes back | `[W32]` `GLIDE2X._grSstWinClose` and `SetCooperativeLevel` lines | yes |
| | Apache Longbow `fixtures/apache-longbow/mission-end.plan.json`, setup `voodoo3` (#3765) | a Quickstart flight ended with Alt+X: `grSstControl(GR_CONTROL_DEACTIVATE)` gives the display back to its exclusive object, whose 8-bit primary it then restores without setting the mode again | `[W32]` `GLIDE2X._grSstControl@4(00000002)` and `DDRAW.Surface_Restore` after it | yes |

Doesn't reach:

- SetSurfaceDesc: Myth II's textures are single-level, so it doesn't
  reach the complex-surface case (#2206).
- Clipped blits: most of 47 built-in-Windows fixtures draw by locking or
  `BltFast` (#2126).
- DXT blits: Evil Islands and Black & White load DXT textures with
  `IDirect3DTexture::Load` (#2154).
- Indexed draws: Nocturne on the Voodoo3 and Max Payne on the ToadForce
  leave the sparse-draw counters at 0 (#2085).
- Direct3D of any kind: Beasts and Bumpkins, Biosys and The Tone
  Rebellion draw with DirectDraw only (0 draws traced).
- Direct3D's software devices: Urban Assault's "Software" choice draws
  with the game's own renderer, with no Direct3D device (#3270).

## GDI and USER (Win32)

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| MFC42 modal dialogs | LEGO Island CONFIG.EXE, `fixtures/lego-island-portable/music.plan.json`, voodoo3, 30000 (#4816) | Toggle Music, accept, then cancel on the second launch. Both runs close via OnCancel and exit zero. | Two `[W32] MFC42.CDialog_OnCancel` calls in emulator.log | yes |
| MFC42 reflected messages, a list box of a derived class | Infestation SelDisp.exe, `fixtures/infestation/display.plan.json`, voodoo3 | The list box's table holds MFC42's own methods. One that is missing ends the program with code FF before the first picture. | `[W32]` `MFC42.CListBox_OnChildNotify` in emulator.log | yes |
| MFC42 modeless dialogs, command routing and reflected messages | Combat Flight Simulator without its MFC42.DLL, `fixtures/combat-flight-simulator-portable/free-flight.plan.json`, voodoo3, 30000 | Free Flight, a take-off, back to the menu and Exit with code 00. The game draws its buttons and list itself. | `[W32]` `MFC42.CWnd_OnCommand` and `MFC42.CDialog_OnCtlColor` in emulator.log | yes |
| Palettes | Metal Marines (intro and command info), 100000, `cpu=pentium` (#2139) | 301 foreground `RealizePalette` calls | `[W32]`/`[W16]` `SelectPalette(..., 0)` then `RealizePalette` | yes |
| | Memphis Math (title, log-in, Objective Selection, path screen), `windows_color_depth=8`, 100000 (#2139) | 175 | as above | yes |
| | This Means War! (#2045, #2024) | | as above | yes |
| 8-bit desktop: halftone palette, DIBs | Wizardry 7 Gold `gdi-halftone-reference\`, `cinepak8-reference\` (#1715, #1736) | compared with readbacks from Windows 98 SE on 86Box | the probe's pixels | yes |
| Regions | Metal Marines (title, island editor) (#2284) | 13,000 combines | probe build's count of combines | yes |
| | Memphis Math's `INSTALL.EXE` dialog (450), Chaos Overlords power-on to the title (130) (#2284) | | as above | yes |
| SaveDC and RestoreDC | Caesars Palace 2000 US CD launcher, `fixtures/probe-mfc42-intro-draw/launcher.plan.json`, 30000 | saves and restores level 1 while drawing the launch window | `[W32]` `GDI32.RestoreDC` at 0040149A and 004012E4 | yes |
| Bitmaps and memory DCs | Civilization II `fixtures/civilization-2/civilopedia.plan.json` (#2336) | `CIV2.EXE` selects the stock bitmap back about 200 times a session | `[W32]` `SelectObject`, `DeleteObject` | yes |
| | Beetle Crazy Cup's launcher (#2169) | the only program that passes a DC to `DeleteObject`, of the logs in 619 work folders | as above | yes |
| Blits from DIB sections to a DirectDraw display mode | Deadlock II: Shrine Wars (CD), `fixtures/deadlock-2/tutorial-chat.plan.json`, 100000 (#2622) | draws everything with `BitBlt` from DIB sections with color tables to its window in DirectDraw's 640x480x16 mode, and never locks, blits or flips a surface: 36,622 `BitBlt`, 199 `CreateDIBSection` and 25 `SetDIBColorTable` in 200 s (f4c8e5f1) | `[W32]` `GDI32.BitBlt` and its "more" lines | yes |
| `GetObject` of a DIB section into a `DIBSECTION` | Magic: The Gathering (1997), Shandalar to a duel's first turns, `svga_voodoo3` (#3020) | the game's bitmap teardown at 004F456E reads the `DIBSECTION` and closes `dshSection`: nine calls in a duel | `[W32]` `GDI32.GetObjectA(..., 00000054, ...)` | not tried |
| | Not reached: Deadlock II's `tutorial-chat` scene (194 `GetObjectA` calls) and Men in Black's runs ask only for a `BITMAP` (`00000018`), and no log in the work folders asks for 84 bytes (#3020) | | | |
| Bitmap fonts and the System font | Castle of the Winds 1, Kye, Klotz, Jewels, Missile Attack, Mah Jongg for Windows (Win16 shareware), 20000, shots at 6 and 10 s (#2282) | | the text drawn in the System font differs only where expected | yes |
| | Outlaw Racers' installer `SOLDSET.EXE` (#2208) | `realized_of` | as above | yes |
| TrueType text | CyberStorm 2's preferences, then the Terrain tab (#2287, #2358) | labels in Arial: 395 label pixels change with Windows 98's fonts | the labels' pixels | yes |
| | Earthworm Jim 3D `fixtures/earthworm-jim-3d/dialogue.plan.json`, 150000 (#4544) | glyphs wider than 64 pixels from an added font: it adds `Funhouse.ttf` and draws each letter at 192 pixels to the em with DrawTextA into a DirectDraw surface's DC, then reads GetCharABCWidthsA; its menus and dialogue are that text | `[W32]` `GDI32.AddFontResourceA`, `USER32.DrawTextA`, `GDI32.GetCharABCWidthsA`; the shots' text | yes |
| Kerning pairs and GetFontLanguageInfo | Chemicus (2000), the Learn part's index, `windows_color_depth=32`, `windows_resolution=800x600` (#4176) | Director's text Xtra asks for the pairs of Arial at 256 pixels and kerns its titles with them: about 130 GetKerningPairsA calls entering the index | `[W32]` `GDI32.GetKerningPairsA` with a count other than 0 | no (a state; no plan yet) |
| | JumpStart Around the World `fixtures/jumpstart-around-the-world/start.plan.json`, 30000 (#4176) | Director's text Xtra calls GetFontLanguageInfo three times as it starts, and no GetKerningPairsA by 90 s | `[W32]` `GDI32.GetFontLanguageInfo` | yes |
| USER messages, painting, clipping | Max Payne's InstallShield 6 setup, welcome and licence pages (#2217) | transparent statics | a probe build's log line where the order changes; `[W32]` `WM_PAINT` | yes |
| | The Art of Magic's InstallShield 6 setup, 100000 (#2295) | | as above | yes |
| | Chaos Overlords 1.1 (GOG, unwrapped), the map on turn 1 (#2229) | menu tracking | as above | yes |
| | Anachronox's InstallShield 6 (#2143) | the only click that activates with a capture | as above | yes |
| SetWindowPos frame changes in place (DrawMenuBar, scroll bars) | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#2682) | DrawMenuBar in every WM_PAINT of a top-level window | the paused window's pictures and instructions | yes |
| | ACM 1918 `fixtures/acm-1918/intro.plan.json`, 200000 (#2682) | SetScrollInfo of its driver dialog's list box, a child | `[W32]` `SetWindowPos` with flags 37h on the list box (1) | yes |
| DefWindowProc's WM_WINDOWPOSCHANGING (WM_GETMINMAXINFO) | Rage Rally `fixtures/rage-rally/goldstone-race.plan.json`, 150000 (#2700) | `SetWindowPos` with SWP_NOSIZE (13h) on its overlapped, sizable main window: 253 fewer instructions from the first stop once no WM_GETMINMAXINFO comes, the pictures the same | `[W32]` `SetWindowPos`; `icount` at the stops | yes |
| | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#2700) | `SetWindowPos` and DrawMenuBar with SWP_NOSIZE on its top-level windows: 1308 fewer instructions between `paused` and `paused`+3 s, the pictures the same | `icount` since the wait | yes |
| | Rodent's Revenge (Win16), its `installed` copy with an overlay, `pentium`, 32 MB, 60000, 30 s from power-on (#3179) | `MoveWindow` of its main window as it lays out the board, 28 calls of it and `SetWindowPos`, one with a height of 7D0h, over the maximized and the tracking size: the size limits, not only the messages | `[W16]` `USER.MoveWindow` and its `[W32]` line | yes |
| | Max Payne's InstallShield 6 setup, Install clicked at 121 s, welcome page; The Art of Magic's InstallShield 6 setup, welcome page; 100000 (#2299) | a transparent static waits for the one beneath it to paint | a probe build's count of the paint order that waits | yes |
| USER's cache DCs: GetDC, ReleaseDC and released handles | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#2717) | GetDC and ReleaseDC on its window and the screen, the launcher's dialog and the paused window's menu bar | `[W32]` `USER32.GetDC` and `ReleaseDC` (10 calls) | yes |
| | Interstate '76, from `SPLASH.EXE` to an instant melee, cycles auto (#2717) | keeps a released GetDC handle and makes its in-game menus' memory DCs on it; SPLASH.EXE ends while I76.EXE runs | `[W32]` `GDI32.CreateCompatibleDC` on the released handle | no |
| Focus and activation | MechCommander's US CD setup (18 `SetForegroundWindow`), Delta Force's US CD autorun, DirectX and InstallShield setups (#2162) | | `[W32]` `SetForegroundWindow` and `ActivateInQueue` flags | yes |
| Win16 dialog template fonts and units | Invention Studio, `fixtures/invention-studio/setup.plan.json`, 80000 (#4270) | 8-point Helv in the installer, an italic heading that fits only at the older dialog width | `[W16]` `USER.DialogBoxIndirect`, then the second `USER32.DrawTextA` on page two returns 1Ch instead of 38h | yes |
| | Inventor Labs, `fixtures/inventor-labs/setup.plan.json`, 80000 (#4270) | the installer uses dialog resources for its release notes, destination and extraction progress | `[W16]` `USER.DialogBoxParam` twice, then `USER.CreateDialogParam`, wider controls in all three pictures | yes |
| Dialog focus with no tab stops: GetNextDlgTabItem from no control, WM_INITDIALOG's wParam for DS_CONTROL | ACM 1918 `fixtures/acm-1918/intro.plan.json`, 200000 (#3864) | its driver dialog, a visible DS_CONTROL dialog whose controls have no WS_TABSTOP, gets the focus on its first control: 6 more instructions, the pictures the same | `[W32]` `USER32.SetFocus(00000408)` after `SetFocus(00000404)` | yes |
| | Galapagos `fixtures/galapagos/menu-open.plan.json`, setup `svga`, 150000 (#3864) | a DS_CONTROL dialog with no controls: its WM_INITDIALOG's wParam is 0 on both builds, identical runs | a probe build's line at the DS_CONTROL case | yes |
| USER32's cursor display count (`ShowCursor`) | Worms 2, `fixtures/worms-2/match-return.plan.json`, 60000 (#3443) | the match process hides the cursor twice and exits back to the separate front end | `[W32]` two `ShowCursor(FALSE)` calls, the match process's exit, and the front-end cursor at 101 s | yes |
| | Demolition Racer, `fixtures/demolition-racer/race-a68d9c59.plan.json`, 60000 (#3443) | its properties dialog raises and lowers the count, then the game hides the cursor for the race | `[W32]` three `ShowCursor` calls, returning 1, 0 and -1 | yes |
| RLE bitmap resources whose biSizeImage is 0 (`LoadBitmap`, a dialog's `SS_BITMAP` control) | Deus Ex (GOG, unwrapped), `fixtures/deus-ex/menu.plan.json`, setup `voodoo3`, 150000 (#4096) | its configuration dialogs and splash show RLE8 resources with biSizeImage 0 | the dialogs' banner and the run past them to the menu | yes |
| | Airline Tycoon's `DINSTALL.EXE`, from the installed game folder, `fixtures/airline-tycoon/dinstall.plan.json`, 150000 (#4096, #4248) | its only bitmap, resource 114 (90 by 176, RLE8, biSizeImage 0), shows in its dialog | the dialog's picture | yes |
| `SetDIBits` and `CreateDIBitmap(CBM_INIT)`: their time, rows and returns | Konami NFL Football (two-floppy release), started from `[autoexec]`, `machine=svga_s3`, `cpu=486`, `cycles=13569`, `windows_color_depth=8` (#4248) | its helmet animation after the Konami logo uploads each of 13 frames of 416 by 158 (RLE8) into a new bitmap before it draws it | `[W16]` `GDI.SetDIBits` at 04FF:32B1 and its "x12 more" line; the helmet frames in screenshots | not tried |
| | The "Skipper & Skito 1,2,3" CD (German), its `LAUNCHER.EXE` from `[autoexec]`, `cpu=pentium_ii`, `windows_color_depth=16` (#4248) | the InstallShield wizard it starts shows an 8-bit DIB made with `CreateDIBitmap(CBM_INIT)` | `[W32]` `GDI32.CreateDIBitmap(..., 00000004, ...)`; the wizard's picture | not tried |
| | Kye, Jewels and Castle of the Winds 1 (Win16 shareware), `fixtures/kye/start.plan.json`, `fixtures/jewels/start.plan.json`, `fixtures/castle-of-the-winds-1/start.plan.json`, 20000 (#4248) | the 16-bit `LoadBitmap` of their pictures, which USER makes with `CreateDIBitmap`: 3, 48 and 62 calls by 20 s | `[W16]` `USER.LoadBitmap` and its `[W32]` `LoadBitmapA` line | yes |
| Win16 `FindResource`, `LoadResource` and `LockResource`: their time | Shadowgate (Win16), `fixtures/shadowgate/start.plan.json`, 20000, the default 486 (#4369) | finds, loads and locks its resources of types 2 and 10 with KERNEL's calls: 16 `[W16]` lines by 20 s | `[W16]` `KERNEL.FindResource`; the instruction counts change, the pictures don't | yes |
| | Rodent's Revenge (Win16), `fixtures/rodents-revenge/menus.plan.json`, 60000 (#4248) | its menus, then New Game and a few moves: 16-bit `CreateDIBitmap` (5), `StretchDIBits` (2), `LoadBitmap` (8), `CreateBitmap` (1) and 1,323 `BitBlt` by 35 s | `[W16]` `GDI.CreateDIBitmap` and `GDI.StretchDIBits` | yes |
| | Civilization II `fixtures/civilization-2/civilopedia.plan.json` (#4248) | one 16-bit `SetDIBits` of 16 lines of RLE codes into a 16 by 16 monochrome bitmap from `CreateBitmap`, which returns 1 as on Windows 98 SE (16 on main); 14 `StretchDIBits`, 2 `StretchBlt`, 36 `LoadBitmap`, 71 `CreateBitmap` | `[W16]` `GDI.SetDIBits` at 2507:0148 | yes |
| | Galapagos `fixtures/galapagos/menu-open.plan.json`, setup `svga`, 150000 (#4248) | 12 `LoadImageA` and 2 `LoadBitmapA`, and 14 `StretchBlt` calls of its launcher and paused window | `[W32]` `USER32.LoadImageA` and `GDI32.StretchBlt` | yes |
| | Tonka Construction `fixtures/tonka-construction/intro.plan.json` and Wizardry Gold `fixtures/wizardry-7-gold/start.plan.json` (#4248) | 443 and 104 `WinGBitBlt` calls, the equal-size loop of GDI's blits on an 8-bit screen; no upload | `[W32]` `WING32.WinGBitBlt` | yes |
| Enhanced metafiles: `GetEnhMetaFileA`, `SetEnhMetaFileBits`, `PlayEnhMetaFile` into a printer's DC and a window | Skipper & Skito: 1,2,3 (German CD), `fixtures/skipper-and-skito-123/print.plan.json` and `klopaedie.plan.json`, 150000 (#4509) | prints a worksheet and a 123-klopädie page through `PlayEnhMetaFile` into the printer's DC (`[printer] output=pdf`), then its screensaver `MM123.SCR /s` makes 6 metafiles with `SetEnhMetaFileBits` and plays them into its window; main stops at `GetEnhMetaFileA` and `SetEnhMetaFileBits` | `[W32]` `GDI32.PlayEnhMetaFile`; the run's PDFs | yes |
| GDI's stretch picks, what blits give back, and DrawIconEx at another size (#4509) | Galapagos `fixtures/galapagos/menu-open.plan.json`, setup `svga`, 150000 (#4509) | its paused window: a `COLORONCOLOR` `StretchBlt` through `MERGECOPY` of 320 by 200 pixels from a bitmap of the screen's format into the window at 634 by 436, whose picks differ from main's (it gives back 200, 1 on main), and the caption's icon drawn at 16 by 16 | `[W32]` `GDI32.StretchBlt` at 00436179; the paused window's picture and caption icon | yes |
| | Rodent's Revenge `menus` (1,323 Win16 `BitBlt`, 2 `StretchDIBits`), Deadlock II `tutorial-chat` (36,621 `BitBlt`, from DIB sections), Tonka Construction `intro` (443 `WinGBitBlt`) and Earthworm Jim 3D `dialogue` (TrueType glyphs at 192 pixels, at the cell's height, which main already drew from outlines) (#4509) | blits at their size and glyphs that #4509 draws as main does: the same pictures and instruction counts at every stop on main 0cce3714b and #4509 a2f86dcd3 (Rodent's Revenge also at 56afce282). Only the values that Deadlock II's `BitBlt` and Tonka's `WinGBitBlt` give back differ (the section's rows, as on 98 SE; 1 on main), and the games run the same instructions either way | `[W16]`/`[W32]` `BitBlt`, `WING32.WinGBitBlt`, `GDI32.CreateFontIndirectA` | yes |
| Resources | Stratosphere's CD setup (InstallShield 5), The Art of Magic's CD setup (`FindResourceExA` for language 0009h), Stratosphere installed to its menu; 150000, `svga_voodoo3` (#2160) | | `[W32]` counts of `FindResourceA`, `LoadStringA`, `LoadBitmapA` | yes |
| The desktop's depth (`windows_color_depth`) | Leadfoot `d3d-race` to 73.7 s, Memphis Math's `INSTALL.EXE`, Max Payne windowed (`-window`) (#2318) | | `/api/status` `video` mode | yes |
| The desktop's display modes (`EnumDisplaySettings`, `ChangeDisplaySettings`) on a ToadForce | American McGee's Alice, `ALICE.EXE +map garden1` at 640x480, ToadForce OpenGL, `cycles=auto` (#3233) | sets its fullscreen mode with `ChangeDisplaySettingsA(..., CDS_FULLSCREEN)` after reading the current one | `[W32]` `EnumDisplaySettingsA(0, -1, ...)` and `ChangeDisplaySettingsA` (1 each) | no |
| `ChangeDisplaySettings` that changes the desktop's depth | Wages of War `fixtures/wages-of-war-installed/intro.plan.json`, setup `voodoo3-desktop`, 100000 (#3342) | sets 640x480 at 8 bits on a 32-bit desktop, and stops with "must be run in 256 color mode" if the depth stays; its `voodoo3` setup (`windows_color_depth=8`) asks for the depth the desktop has | `[W32] ChangeDisplaySettings: the desktop is now 8 bits a pixel` | yes |
| Hooks on a program's own thread | Where in the U.S.A. is Carmen Sandiego?, the disc's menu, `fixtures/where-in-the-usa-is-carmen-sandiego/setup-menu.plan.json`, 100000 (#2442) | two hooks with module 0; sets no hook on another process's thread | `[W32]` `SetWindowsHookExA` (2) and `CallNextHookEx` (4) | yes |
| The CBT hook's HCBT_ACTIVATE | Where in the U.S.A. is Carmen Sandiego?, the disc's menu, `fixtures/where-in-the-usa-is-carmen-sandiego/setup-menu.plan.json`, 100000 (#3846) | its WH_CBT hook gets one HCBT_ACTIVATE, when the menu's window is activated, and passes it on; it refuses none | `[W32]` `CallNextHookEx` with code 5 (1 of 5) | yes |
| `FreeLibrary` | Magic and Mayhem, the disc's menu, `fixtures/magic-and-mayhem/menu.plan.json`, 100000 (#2442) | frees three DLL files and the built-in COMCTL32; frees no hook's DLL | `[W32]` `FreeLibrary` calls (6, and a line for 2 more) | yes |
| Matching a loaded DLL to a name or a path | Magic and Mayhem, the disc's menu, `fixtures/magic-and-mayhem/menu.plan.json`, 100000 (#2691) | InstallShield 5's engine loads DLLs by full path, and the menu loads and frees COMCTL32 by name; loads no two DLLs of one name | `[W32]` `LoadLibraryA`, `GetModuleHandleA` and `FreeLibrary` calls and results | yes |
| | Star Trek Deep Space Nine: The Fallen, `DS9.EXE` to the intro, `svga_toadforce`, 512 MB (#2755); Rune Gold 1.07, `RUNE.EXE` to the title (#2755); no plan yet | Unreal's `Core.dll` binds its packages by a full path without `.DLL` (`...\SYSTEM\Window`) while the program's imports have loaded them | `[W32]` `LoadLibraryA` from `Core.dll`, and no second `_initterm` of the DLL it names | yes |
| | Devastation's CD setup (InstallShield 7), its licence page (#2691) | the engine loads two files named `ISRT.DLL` by their full paths | the licence text, readable | yes |
| Supplied IPHLPAPI loaded by name | `tests/win32/data/getadaptersinfo/load.c` with `fixtures/probe-loadlibrary-relative/lldll.c` built as IPHLPAPI.DLL beside it, Windows 98 SE, 100000 (#4693) | Loads twice, releases both references, then loads and frees again | Three `LoadLibraryA` and three `FreeLibrary` calls, module counts 5, 6, 6, 6, 5, 6, 5 with the marker filter throughout | yes |
| Windows 98's optional DLLs (`loader::from_windows_98`): WININET | Myth III 1.3.1, `fixtures/myth-3/yursgrad-battle-450k.plan.json`, 450000 (#3372) | QuickTime 5's `QuickTime.qts` in the system folder loads `WININET.DLL` by name at both of its starts, calls none of its functions in the scene, and frees it | `[W32]` `LoadLibraryA` from `QuickTime.qts` returning BF3C0000, or main's "needs WININET.DLL" line | yes |
| KERNEL32 critical sections | Biosys (#1343) | 27 critical sections | `[W32]` critical section calls | yes |
| MSVCRT's scanf family reading its format (`stdio::scan_format`) | Heavy Gear II `fixtures/heavy-gear-2/instant-action.plan.json`, 150000 (#4516) | splits its menus' lists with `sscanf` and a scanset whose `]` comes after a 0 in the format; the Instant Action screen lists the terrains by their whole names only when the format goes on past the 0 | the list in the picture of the `instant-action+1000` stop, and its `wait_frame` being met | yes |
| | Sorry! `fixtures/sorry/four-computers.plan.json`, 200000 (#4516) | reads a file with 259 `fscanf` calls as it starts (6 logged, then a "more" line of 253), with no scanset; main and #4516 merged with #4520 gave identical runs (5a8e4794, d8bda1683) | `[W32]` `MSVCRT.fscanf` | yes |
| MSVCRT20's iostream classes (`ostrstream`, `ostream`'s inserters) | Magic: The Gathering - BattleMage, `fixtures/mtg-battlemage/intro.plan.json`, 150000 (#3014) | the only program known to import them: its film codec `DUKDLL95.DLL` makes one `ostrstream` and calls the inserters and `endl` 174 times by 175 s (5e211026) | `[W32]` `MSVCRT.??0ostrstream@@`, `??6ostream@@` and `?endl@@` lines, with their "more" lines | yes |
| KERNEL32 global atoms | Where in the U.S.A. is Carmen Sandiego? 3.5.3, Windows 95 version, `PROG\CSUSA.EXE` from the prompt with the CD, 100000 (#2591) | GlobalFindAtomA, GlobalAddAtomA and GlobalDeleteAtom as it starts | `[W32]` the three calls | yes |
| Static etched frames | Galapagos `fixtures/galapagos/menu-open.plan.json`, the launcher; Glover's `config.exe`, `fixtures/glover/config.plan.json`, the Controller page; 150000 and 100000 (#2683) | controls before an etched frame, inside it | the controls' pixels | yes |
| COMCTL32 property sheets | Outlaw Racers' setup, its last sheet (#2197) | a PropertySheet wizard | the sheet's pixels | yes |
| | Earthworm Jim - Special Edition, `fixtures/earthworm-jim-se/full-screen.plan.json`, 150000 (#5036) | a modal sheet with an owner, ended with OK three times; the game goes full screen as it returns, and leaves full screen again if it gets `WM_ACTIVATEAPP` TRUE | `[W32]` `COMCTL32.PropertySheetA` (3), and `video.width` 320 at the stops named `full-screen` | yes |
| | Final Fantasy VIII's `FF8Config.exe`, `fixtures/final-fantasy-8/config.plan.json`, 150000 (#5036) | a modal sheet without an owner, ended with OK and with its close box | `[W32]` `COMCTL32.PropertySheetA` (2) and `KERNEL32.ExitProcess(00000000)` after each | yes |
| COMCTL32 `ILC_COLOR8` image lists | MechCommander Gold's Mission Editor (`MCEditor.exe`), `fixtures/mechcommander-gold/mission-editor-terrains.plan.json`, 150000 (#4645) | 13 48x48 terrain thumbnails and top toolbar icons added with `ImageList_Add` to `ILC_COLOR8` lists | **Map Features -> Terrains** thumbnails and top toolbar pixels at `new-mission-dialog+12000` (36814 pixels change with PR #4646) | yes |
| GameOS startup (`MSVCRT.isleadbyte`, VMM `Out_Debug_String`, `CR4.PCE`) | MechWarrior 4: Vengeance (`MW4.EXE`), `fixtures/mechwarrior-4-vengeance/roster.plan.json`, 150000 (#4355) | `MW4.ICD` calls `MSVCRT.isleadbyte` 256 times each from `0041E030` and `00422340` at startup, and `GameOS.vxd` calls VMM `Out_Debug_String` (`0001_00C2h`) and sets `CR4.PCE` (bit 8); pre-#4661 builds exit with `ExitProcess(0xFF)` before the Configuration Utility dialog | `[W32]` `MSVCRT.isleadbyte`, `[VMM] Out_Debug_String: In GetVersion!!!`, and `roster` stop reaching the 3D-backed Roster screen (957 flips, 175,100 triangles) | yes |
| COMCTL32 status bars: placement on WM_SIZE | Warhammer 40,000: Chaos Gate's Mission Builder, `WH40K_TD.EXE`, `svga_toadforce`, cycles auto; File menu opened and closed with Esc (#2955) | `CreateStatusWindowA` with `WS_DLGFRAME`, in a maximized window | the bar's rows and its "Ready" text | no |
| | Rage of Mages' Map Editor, `Map Editor.exe`, `svga_voodoo3` (#2955) | a bar without a frame (style 5400014E); the editor starts minimized, so the bar isn't on screen | `[W32]` `StatusWndProc` WM_SIZE (0005h) | no |
| WinG (`WING32.DLL`) | Warhammer: Shadow of the Horned Rat, Windows 95 version (GOG, unwrapped), `fixtures/warhammer-shadow-of-the-horned-rat/intro.plan.json`, 100000 (#2584) | the built-in WinG's recommended format, bitmaps and blits, from the game's start | `[W32]` `WING32.WinGRecommendDIBFormat`, twice | yes |
| | Tonka Construction (July 1996 CD), `fixtures/tonka-construction/intro.plan.json`, 112500 | the 8-bit intro up to the blank Time Card, with full palette writes and partial blits | `[W32]` `WING32.WinGSetDIBColorTable` twice for 256 entries each and 443 `WING32.WinGBitBlt` calls by 75 s from power-on (1ad5abebc) | yes |
| `LoadImageA` from a file at a given size | Men in Black: The Game, `fixtures/men-in-black/hallway.plan.json`, 30000 (#2565) | bitmaps stretched to the size asked for, with `LR_CREATEDIBSECTION`: the menu's and the inventory's 640 by 480 pictures and the inventory's icons | `[W32]` `USER32.LoadImageA` with a width and height (28 calls logged, 8 count lines) | yes |
| COMDLG32: the Explorer-style file dialog | Windows 98 SE's Notepad from a folder named by its short name (`CD \TEXTFI~1`, `Text Files`), File, Open, `C:\TEXTFI~1` typed and Enter, a file opened, `cycles=auto` (#2769) | GetOpenFileNameA with the Look in box, the view and the file name box | the Look in box's label | no |
| | Star Wars: Yoda Stories, `fixtures/star-wars-yoda-stories/save-load.plan.json`, 100000 (#3949, #4030) | the game's File, Save World and Load World: a Save As dialog saved with Enter, then an Open dialog with `savegame` typed over the selected filter, which takes the default extension `wld` | `[W32]` `COMDLG32.GetSaveFileNameA` and `COMDLG32.GetOpenFileNameA`, once each; `savegame.wld` in the overlay | yes |
| | Windows 98 SE's Notepad, `fixtures/notepad-98se/open-typed.plan.json`, 100000 (#4030) | Save As and Open with `note` typed: the file type's extension `txt` added, the file saved and opened | `[W32]` `COMDLG32.GetSaveFileNameA` and `COMDLG32.GetOpenFileNameA`, once each; `My Documents\note.txt` in the overlay | yes |
| DefWindowProc's hit test and double clicks on captions, minimized windows | Windows 98 SE's Notepad with a 200-line file: its minimize button, then the restore button of its minimized caption, `cycles=auto` (#3104) | a caption with every box; the restore click goes through the minimized window's hit test | the minimized caption's pixels, and whether the window comes back | no |
| Scroll bar tracks (WM_CTLCOLORSCROLLBAR) | Windows 98 SE's Notepad with a 200-line file; Castle of the Winds 1 (Win16), Start New Game, Character Creation, `cycles=auto` (#3107) | Notepad's window has both scroll bars; the Win16 dialog has four scroll bar controls | the tracks' pixels | no |
| SHELL32's special folders (`SHGetSpecialFolderLocation`) | Stratosphere's CD setup (InstallShield 5), `D:\SETUP\SETUP.EXE` into an empty C:, Minimal Install, to Select Program Folder; `svga_voodoo3`, `cycles=auto` (#3046); `fixtures/stratosphere/setup.plan.json`, 150000 (#3341) | gets Programs (CSIDL 2) and StartUp (CSIDL 7) and lists the folders in Programs: Accessories, Online Services and StartUp since #3341 | `[W32]` `SHELL32.SHGetSpecialFolderLocation` lines | yes |
| EDIT controls: WM_SETREDRAW on a multiline edit | Windows 98 SE's Notepad opening a 200-line text file from the command line, `cycles=auto` (#3052) | sends its multiline edit WM_SETREDRAW FALSE and TRUE while it loads the file | `[W32]` `SendMessageA(..., 0000000B, ...)` from 0040361A and 004036AE | no |
| Rich edit controls: RICHED32's and RICHED20's classes | Age of Empires Gold Edition's setup (`AOESETUP.EXE` from its disc) into an empty C:, `windows_version=98se`, `svga_s3`, `pentium_ii`, 64 MB, 60000, Install at 41 s, Continue at 61 s (#3196) | loads RICHED32.DLL and shows its licence in a RICHEDIT control, with EM_STREAMIN | `[W32]` `RICHED32.RichEditWndProc` with EM_STREAMIN (00000449) | yes |
| | Adventure Pinball: Forgotten Island's setup (`SETUP.EXE` from its CD), `windows_version=98se`, `svga_toadforce`, `pentium_iii`, 128 MB, 60000 (#3196) | Unreal's `UWindowManager` asks GetClassInfoExA for RichEdit20A and RichEdit20W after loading RICHED20.DLL, and registers its own classes from them | `[W32]` `USER32.GetClassInfoExA` and `RegisterClassExA` after RICHED20.DLL loads | yes |
| ShowWindow minimizing and restoring, ShowOwnedPopups | Windows 98 SE's Notepad, `fixtures/notepad-98se/minimize.plan.json`, 100000 (#3223) | its minimize button, then a double click on its minimized caption; no owned window | `[W32]` `USER32.ShowOwnedPopups` lines (2) | yes |
| | Outpost 2, `fixtures/outpost-2/help.plan.json`, 150000 (#3223) | a full-screen popup owned by the minimized window, and a dialog that the popup owns, hidden and shown again | as above, and the help viewer's window on the screen at 45 s | yes |
| | 3D Ultra Pinball: Thrillride, `fixtures/thrillride/readme.plan.json`, setup `toadforce`, 60000 (#3853) | minimizes its window with SW_MINIMIZE while it is the foreground window, in its 800x600 DirectDraw mode, which gives the activation away and the desktop's mode back | `[W32]` `ActivateOtherWindow` right after `USER32.ShowWindow(00000404, 00000006)` | yes |
| SetWindowPos and MoveWindow of a minimized top-level window; minimized windows on a display change | 3D Ultra Pinball: Thrillride, `fixtures/thrillride/readme.plan.json`, 60000 (#3250) | minimizes its window in its 800x600 mode, moves the minimized window 38 pixels down with MoveWindow, the desktop's 640x480 comes back, and the caption's restore button brings it back | `[W32]` `USER32.MoveWindow(00000404, 00000000, 00000266, ...)`; the minimized caption at the bottom left at 77 s | yes |
| | Windows 98 SE's Notepad, `fixtures/notepad-98se/minimize.plan.json`, 100000 (#3250) | ShowWindow's moves of the window as it minimizes and restores it, with SWP_STATECHANGED; no program's move of a minimized window | `[W32]` `SetWindowPos` with flags 8074h and 8060h | yes |
| MessageBox: when the box shows; EnableWindow of a window whose child has the focus | Windows 98 SE's Notepad, `fixtures/notepad-98se/save-prompt.plan.json`, 100000 (#3715) | Alt+F4 with changed text asks whether to save in a MessageBoxA it owns, which disables Notepad while its edit control has the focus; Escape cancels and typing goes on | `[W32]` `USER32.MessageBoxA(00000404, ...)` and `USER32.EnableWindow(00000404, 00000000)` | yes |
| CreateWindowExA class lookup and menu handles | Galapagos `fixtures/galapagos/menu-open.plan.json`, setup `svga`, 150000 (#4256) | launcher and game use the executable, the Open dialog and its controls use COMDLG32 | `[W32]` CreateWindowExA with modules 00400000 and BFC80000 through 44300 ms, LoadMenuA result 00020010 passed to the game window | yes |
| CreateWindowEx and USER32's test of childness (WS_CHILD with or without WS_POPUP) | Galapagos `fixtures/galapagos/menu-open.plan.json`, setup `svga`, 150000 (#3311) | its launcher dialog, child buttons (50010000) and a top-level DirectDraw window; no window has both styles | `[W32]` `USER32.CreateWindowExA` lines | yes |
| ShowWindow with SW_SHOWNORMAL of a shown window | The Sims `fixtures/the-sims/live.plan.json`, setup `toadforce`, 200000 (#3311) | calls ShowWindow(SW_SHOWNORMAL) three times on its main window, which it made visible | `[W32]` `USER32.ShowWindow(00000414, 00000001)` from 0053C4EB | yes |

Doesn't reach:

- Bitmaps: Max Payne `intro-menu` and MDK2 `demo` were run for #2169
  and show only that nothing else moved.
- TrueType: Castle of the Winds 1, Squirmer, Mah Jongg's VIEWSET,
  Beetle Crazy Cup to car select, TILES: no TrueType face in 30 s
  (#2287). The Art of Magic's InstallShield setup draws with bitmap
  fonts on a fresh C: (#2303).
- Fonts: SkiFree draws in another font (#2282).
- USER: no fixture program creates a `WS_EX_TRANSPARENT` window but
  those setups (#2295). The Art of Magic, Stratosphere, MDK2 and Max
  Payne setups reach no click with a capture (#2143).
- USER: BeginPaint keeping an erase the window didn't do (#2594).
  Magic and Mayhem's menu, Enemy Infestation's and Aliens versus
  Predator's setups to their Welcome page, and Carmen Sandiego's disc
  menu call BeginPaint, but none of their windows answers
  WM_ERASEBKGND with 0.
- USER: a transparent window left in the visible region of the windows
  beneath it, and repainted over a window shown, moved or raised under
  it, is reached only by Diablo's Select Hero screen. The Max Payne and
  Art of Magic InstallShield 6 welcome pages don't reach it, and nor do
  Sorry!'s title and its PLAY screen, which reach no changed code at all
  (#2299).
- Resources: no program at hand calls `SendMessageTimeoutA` (#2160).
- COMCTL32 wizards and edit controls: setups' paged licence boxes would
  reach Page Down (#2241); MFC's AddPage sends `PSM_ADDPAGE` only once
  the sheet exists (#2210).
- MSVCRT20's file streams: `DUKDLL95.DLL` also imports `ifstream`,
  `ofstream`, `fstream`, `stdiobuf` and `istream::read`, but
  BattleMage's intro to its menu calls none of them (5e211026).
- USER: ShowWindow with SW_SHOWNORMAL of a shown window (#3311).
  Galapagos `menu-open` and Civilization II Multiplayer Gold's `setup`
  call it only on hidden windows.

## Win16

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| WIN87EM's `__fpMath` (Visual Basic's `Int`) and the 16-bit `SubtractRect` | Space Empires II (Visual Basic 3), `fixtures/space-empires-2/new-game.plan.json`, 60000 (#4988) | its stars' colours are `QBColor(Int(Rnd * 16))`, and its VSVBX.VBX control calls `SubtractRect` 66 times by 49 s | `[W16]` `USER.SubtractRect`; without `__fpMath` it stops with an error box | yes |
| | Rodent's Revenge (Visual Basic 1), `fixtures/rodents-revenge/menus.plan.json`, and Mordor (Visual Basic 3), `fixtures/mordor/opening.plan.json` (#4988) | both call `__fpMath`: the cat of Rodent's Revenge starts elsewhere than on a build that doesn't round, Mordor's pictures are the same | `[W16]` `WIN87EM.__fpMath` | yes |
| KERNEL selectors and tasks | SimTower demo's `SETUP.EXE` (Microsoft Setup bootstrapper) (#2283) | 31 picks differ from first fit | probe build's log line in the changed pick | yes |
| | Castle of the Winds 1, 100000 (#2349) | USER's DGROUP | as above | yes |
| A task that ends while another one runs | Civilization II: Multiplayer Gold Edition, `fixtures/civilization-2-multiplayer-gold/indeo.plan.json` and `fixtures/civilization-2-multiplayer-gold/setup.plan.json`, 112500 (#2444) | the Indeo setup's first task, EXTSTUB, ends without answering a message that ISSET_SE sent to all windows and waits for | `[W16]` ISSET_SE's `USER.SendMessage(FFFF, ...)`, then "ended with exit code" for EXTSTUB's task; on a build that answers, ISSET_SE's next `USER.SendMessage(FFFF, ...)` follows | yes |
| | SimTower demo, `fixtures/simtower-demo/setup.plan.json`, 100000 (#2444) | the setup's second task, DSHELL, ends before its first, BOOTSTRP, after USER has made windows; whether a message was waiting isn't shown | `[W16]` "ended with exit code" for DSHELL's task, before BOOTSTRP's and after `USER.CreateWindow` | yes |
| Memory figures (GetFreeSpace, GlobalCompact, MemManInfo, DPMI 0500h) and THHOOK's selector table | Memphis Math (title, log-in, Objective Selection), `fixtures/memphis-math/login-objective.plan.json`, 100000 (#3741) | calls GlobalCompact eight times; it doesn't read THHOOK, so the table's use isn't shown, only its upkeep on each LDT write | `[W16]` `KERNEL.GlobalCompact(...)` | yes |
| | GeoSafari History (1997), `fixtures/geosafari-history/start-game.plan.json`, 80000 (#3741) | Director 5's projector counts THHOOK's table and sizes its cast memory from MemManInfo and GetFreeSpace | the projector's count at 0B57:04F2 (debug server) | yes |
| GetWinFlags and `__WINFLAGS` | Castle of the Winds 1 (1993), `CASTLE1.EXE` to its title, `svga`, 100000, shots at 8, 12, 16 and 20 s (#2650) | calls GetWinFlags once as it starts, and imports `__WINFLAGS`, which the log doesn't show | `[W16]` `KERNEL.GetWinFlags() = ...` | yes |
| A Win16 list box's index FFFFh, and a message box's DWL_DLGPROC under CTL3D | NFL Football for Windows, `fixtures/nfl-football/save-open.plan.json`, setup `depth8`, 100000 (#4694, #4594) | its Open dialog sends the empty Leagues list LB_SETCURSEL with FFFFh when the Games list gets the focus, then opens the game it saved. The empty list has nothing selected whether FFFFh is read as -1 or as 65535, so no picture shows how it was read, and with no league saved, the scene doesn't show #4017's wrong file. CTL3D reads DWL_DLGPROC of File, Exit's two message boxes and calls through it, which faulted before #4594 | `[W16]` `USER.SendDlgItemMessage(..., 414, 407, FFFF, 0)` at 050F:6454, `USER.MessageBox` at 04FF:111C and 04FF:1145, and CTL3D's `USER.GetWindowLong(..., 4)` at 0547:11A4 | yes |
| Windows 3.1's millisecond clocks and timers (`Win31Ticks`): USER's GetTickCount and GetCurrentTime, SYSTEM.DRV's GetSystemMSecCount, SetTimer | Minesweeper (`WINMINE.EXE` of Windows for Workgroups 3.11), `fixtures/windows-3-11-minesweeper/board-timer.plan.json`, `windows_shims=win31`, 20000 (#3703) | calls GetCurrentTime once as it starts, the only clock it reads before it lays its mines, and its board comes out different (not traced further); its clock is a timer of 1000 ms, which comes every 1043 or 1044 ms with the shim, so it shows 20 at 30 s where main shows 21. Traced on #3703 with the shim for timers and the three clocks, and not compared with main: Solitaire sets a timer of 250 ms with a callback, Clock one of 450 ms, Calendar one of 1000 ms, and none of them calls the three clocks; Paintbrush's `PBRUSH.EXE` needs `PBRUSH.DLL`, which wasn't there, so it didn't start | `[W16]` `USER.GetCurrentTime`, then `[W32]` `KERNEL32.GetTickCount` with whole ticks of 54.925 ms, rounded down; `[W16]` `USER.SetTimer(404, 1, 3E8, 0)` | yes |
| Windows 3.1's DIB and resource costs (`Win31DibCosts`, `Win31ResourceCosts`): GDI's SetDIBits, CreateDIBitmap, SetDIBitsToDevice and StretchDIBits; KERNEL's FindResource, SizeofResource, LoadResource and LockResource | Minesweeper (`WINMINE.EXE` of Windows for Workgroups 3.11), `fixtures/windows-3-11-minesweeper/board-timer.plan.json`, `windows_shims=win31`, 20000 (#4700) | draws every square with SetDIBitsToDevice of a 16-colour DIB from its resources, which it finds, loads and locks as it starts; main at f6fbf477e against #4730 at 56571d44e: the same pictures at the five stops, the same answers, and an icount 2 lower at each stop, from the time the shims charge | `[W16]` `KERNEL.FindResource`, `KERNEL.LoadResource` and `KERNEL.LockResource` three times each, `GDI.CreateDIBitmap` once and `GDI.SetDIBitsToDevice` 65 times | yes |
| The 16-bit GetProcAddress | Memphis Math's `INSTALL.EXE`, `fixtures/memphis-math/install-dialog.plan.json`, 20000 (#2544) | looks functions up by name; a name with `#` isn't shown | `[W16]` nine lines of `KERNEL.GetProcAddress`, each with a far pointer, and "x98 more" | yes |
| The 16-bit GetModuleHandle | Memphis Math's `INSTALL.EXE`, `fixtures/memphis-math/install-dialog.plan.json`, 20000 (#2976) | three calls by name find no module, so they are also compared with the modules' file names; a name that only a file name matches isn't shown | `[W16]` `KERNEL.GetModuleHandle(...) = 0` three times | yes |
| WinExec of a Win32 program: its 16-bit module handle and the idle wait | Monster Truck Madness's setup (`SETUP.EXE` from the 1996 CD, built-in 98 SE, empty C:), `svga_voodoo3`, `pentium_ii`, 64 MB, 150000, OK on the welcome dialog at 26 s, shots at 15 to 40 s (#3259) | its Win16 setup WinExecs the Win32 ACMSETUP.EXE and waits for it with FindWindow; GWW_HINSTANCE isn't asked | `[W16]` `KERNEL.WinExec`, then `[W32]` `USER32.WaitForInputIdle` | yes |
| A task's handle table (`SetHandleCount`) | Memphis Math (title, log-in, Objective Selection), `windows_color_depth=8`, 100000 (#2556) | its Btrieve library, `WBTRCALL.DLL`, calls `SetHandleCount(255)` three times; whether it opens more than 15 files isn't shown | `[W16]` `KERNEL.SetHandleCount(FF) = FF`, and the size at PDB+32h in a state saved after it | yes |
| DIRDIB packed bitmaps | Inventor Labs (1996), `fixtures/inventor-labs/dirdib/launcher.plan.json`, 50000 | From power-on to 5 s, the CD launcher creates three packed bitmap DCs and draws text on the first before the license prompt (#4260, 4c5d5181). On 1ad5abeb both requests fail. | `[W16]` loads of `DIRDIB.DRV`, three `GDI.CreateDC` calls returning nonzero handles and `GDI32.TextOutA` succeeding on the first | yes |
| USER and GDI (16-bit) | Memphis Math, Metal Marines (palettes, #2139; regions, #2284; idle skip, #2327) | | `[W16]` log lines | yes |
| | Castle of the Winds 1 and the shareware set (fonts, #2282) | | as above | yes |
| | This Means War! (#1218) | an MFC frame window | as above | yes |
| | Timon & Pumbaa's Jungle Games, `fixtures/timon-and-pumbaas-jungle-games/pinball.plan.json`, 60000 | sprites drawn with `SetDIBitsToDevice` (`DIB_PAL_COLORS`) on a window DC whose viewport origin is (320, 240), each old place erased with `SaveDC`, `ExcludeClipRect`, `SetDIBitsToDevice` and `RestoreDC(hdc, 1)`; from power-on to 107.65 s, 6,593 `SetDIBitsToDevice`, 850 `ExcludeClipRect` and 505 `AnimatePalette` calls (77c2c456) | `[W16]` `GDI.SetDIBitsToDevice`, `GDI.ExcludeClipRect` and `GDI.RestoreDC` lines, with their "more" counts | yes |
| | Metal Marines' CD launcher and setup (#2239) | `ExitWindows` | as above | yes |
| Dialog item functions | Memphis Math's `INSTALL.EXE`, `fixtures/memphis-math/install-dialog.plan.json`, 20000 (#2444) | its 16-bit code calls SetDlgItemText, which goes on to SetDlgItemTextA 10 times; another thread's control or a waiting reply isn't shown | `[W32]` `USER32.SetDlgItemTextA`, with its "more" line | yes |
| Flat thunks (32-bit to 16-bit, ThunkConnect32) | Grom (2002), `BIN\LAUNCH.EXE` from power-on, 100000, shots to 120 s (#2558) | a 16-bit DLL of its joins 32-bit thunk data and is called through QT_Thunk; AllocSelector and FreeSelector | `[W16]` "ThunkConnect32: ... joined with", `[W32]` `QT_Thunk` | yes |
| | Inventor Labs – Transportation (1997), `fixtures/inventor-labs-transportation/signpost.plan.json`, 100000 | From power-on to 111.32 s on c054321da the projector joins twice with `xobglu16.DLL` and calls `QT_Thunk`. With the drive root current, the signpost loads `INETOBJ.DLL` by absolute path, resolves its import `LAUNCH16` and starts Internet Access Setup (#4265) | `[W16]` ThunkConnect32 joins, `[W32]` `KERNEL32.QT_Thunk` and `[W16]` `KERNEL.LoadLibrary` | yes |
| Raw VGA through DISPDIB | Lemmings Paintball, `fixtures/lemmings-paintball/framed-fullscreen.plan.json`, 800x600 desktop, 100000 (#3565) | F4 uses the Win16 raw-mode entry points and returns to a visible framed window | `[W16]` `DISPDIB.DISPLAYDIB` begin and end | yes |
| | Monster Truck Madness, `fixtures/monster-truck-madness/dispdib-intro.plan.json`, Voodoo3, 200000 (#3565) | the opening films use the existing Win32 DisplayDibWindow path and its shared VGA setup | `[W32]` `LoadModule`, `SendMessageA` with DDM_BEGIN (0403h), and the BIOS mode 13h switches | yes |
| Flat thunks (16-bit to 32-bit, SL01) that fix pointers: MapSLFix, UnMapSLFixArray | Great Adventures: Pirate Ship (1997), `fixtures/great-adventures-pirate-ship/intro.plan.json`, to the crew book at 45 s (#3195) | the Director projector's `xobglu16.dll` calls `xobglu32.dll` through SL01 thunks whose 32-bit side fixes pointers with MapSLFix, and returns the target's result across UnMapSLFixArray | `[W32]` `KERNEL32.MapSLFix` and `KERNEL32.UnMapSLFixArray` | yes |
| Win16 library loads from a Win32 client task | WinQuake (Quake, 1996), `fixtures/winquake/start.plan.json`, setup `s3`, 100000 (#4265) | WDIR16 calls LoadLibrary during initialization. All eight stops through 90 s matched on 1ad5abebc and fd6e89153. | `[W32]` `KERNEL32.Win16Serve` followed by `[W16]` `KERNEL.LoadLibrary` returning the WIN87EM handle 0547h | yes |
| Win16 selectors that Win32 code loads (Windows 9x's one LDT) | WinQuake (Quake, 1996), `fixtures/winquake/start.plan.json`, 100000 (#3410) | PMPRO32.DLL loads the selector of its 16-bit half's GlobalDOSAlloc block into ES, and another selector of PMPRO16's; a selector based in private or shared memory isn't shown | `[CPU]` `#GP(0584) at 0137:02CB07BF`, then no unhandled exception there | yes |
| Flat thunks, and Win16 LDT writes while a Win32 process runs | Grom (2002), `fixtures/grom/tutorial.plan.json`, setup `toadforce`, with its second disc, 100000 (#3410) | LAUNCH.EXE's SecuROM DLL joins `SIntf16.dll` with ThunkConnect32, which calls AllocSelector and FreeSelector; GROM.EXE goes on to the first level. With a disc image that has no DPM data (as in #3410), GROM.EXE ends with exit code 6 at about 30 s | `[W16]` "ThunkConnect32: ... joined with" and `KERNEL.FreeSelector` | yes |
| Self-loading NE modules (SELFLOAD): the loader's BootApp and LoadAppSeg, MyAlloc, EntryAddrProc | Grom (2002), `fixtures/grom/tutorial.plan.json`, setup `toadforce`, with its second disc, 100000 (#3778) | `SIntf16.dll` (module DLL16) is a self-loading library, whose loader runs before its entry point | `[W16]` "The loader of DLL16 loaded its segments" | yes |
| | GeoSafari History (1997), `GEOHIST.EXE` from the installed C:, live (#3778) | a self-loading program (a Director projector) with 195 segments, whose loader imports functions by ordinal through EntryAddrProc | `[W16]` "The loader of PROJECTOR loaded its segments" | no |
| TOOLHELP | Outpost 1.51's setup (#2233) | `NotifyRegister` | `[W16]` `NotifyRegister` | yes |
| | Outpost 1.1 from floppies (#1418) | `GlobalEntryHandle` for SmartHeap's owner check | `[W16]` `GlobalEntryHandle` | yes |
| Program Manager DDE | Outpost 1.51's Sierra setup, the WinG SDK's setup (#2338) | AddItem | `[W16]` DDE | yes |
| | The Magic School Bus Explores the Solar System's original CD setup, built-in 98 SE, Voodoo3, 64 MB, 80000 (#3510) | broadcasts the raw DDE initiation and adds three shortcuts | `[W32]` Program Manager DDE conversation and AddItem, then the three shortcuts | yes |
| MMSYSTEM | Battle Beast (#1780) | MIDI output, `timeSetEvent`, waveIn | `[W16]` mmio and MCI calls | yes |
| | The Magic School Bus Explores the Solar System (#2319, #2332) | mmio procedures; MCI `setvideo` | as above | yes |
| | Civilization II `fixtures/civilization-2/civilopedia.plan.json` (#2339, #2357) | waveOut, Indeo 4 films | as above | yes |
| | Memphis Math's opening, `play-and-exit`, 20000 (#2226) | AAPLAY.DLL draws `OPENING.FLC` itself | as above | yes |
| | Timon & Pumbaa's Jungle Games, `fixtures/timon-and-pumbaas-jungle-games/pinball.plan.json`, 60000 | General MIDI music through `midiOutShortMsg`, effects through `waveOutWrite`, one-shot `timeSetEvent` timers and a `timeGetTime` loop; from power-on to 107.65 s, 903 `midiOutShortMsg`, 675 `waveOutWrite`, 238 `timeSetEvent` and 5,706,362 `timeGetTime` calls (77c2c456) | `[W16]` `MMSYSTEM` lines, with their "more" counts | yes |
| COMMDLG: file dialogs, CommDlgExtendedError, PrintDlg | Civilization II, from power-on, its `installed` copy with an overlay, `pentium`, 32 MB, 150000: main menu, Load a Game, Escape, then Load a Game, `tutorial.sav`, OK (#2613) | cancels GetOpenFileName and calls CommDlgExtendedError, then loads a game through the same dialog | `[W16]` `COMMDLG.GetOpenFileName` and `COMMDLG.CommDlgExtendedError` | yes |
| | Notepad of Windows for Workgroups 3.11 (`NOTEPAD.EXE` alone on C:), `windows_shims=win31` (the Minesweeper fixture's `win31.conf`), 20000: typed text, File, Save As, a double click on a folder, a click on its subfolder, Enter, then a name and Enter (#3869) | the old-style Save As dialog: a folder opened by double click, one selected by a click and opened by Enter in the folder list, the file saved there | `[W16]` `COMMDLG.GetSaveFileName`; the file written in the folder's overlay | yes |
| | GeoSafari Animals, Glossary, Print (#2613) | Print-O-Matic calls PrintDlg with PD_RETURNDEFAULT and prints the card | `[W16]` `COMMDLG.PrintDlg` | no |
| COMPOBJ, OLE 2, STORAGE | The Magic School Bus (#2308) | STORAGE compound files | `[W16]` `StgOpenStorage` | yes |
| DOS's EXEC of a Windows program under the `builtin_windows` setting (`win32::prepare`), and the built-in Windows' files shown with it (`dll_files::sync`) | Johnny Castaway's install disk, `fixtures/johnny-castaway/setup.plan.json`, 60000 (#3781) | an InstallShield Windows 3.1 setup typed at D:'s prompt; its stub only says it needs Windows | `[W32]` "The built-in Windows starts for SETUP.EXE (builtin_windows=auto in [emulator])", or nothing with `builtin_windows=false` | yes |
| | Lands of Lore 2, `fixtures/lands-of-lore-2/dos-setup.plan.json`, 60000 (#3781) | an NE `SETUP.EXE` whose 36 KB DOS stub is the game's DOS setup | `[W32]` "... with a DOS program of its own in front ..." under `builtin_windows=auto` | yes |
| | Alien Legacy, `fixtures/alien-legacy/install-solar.plan.json`, and Jorune: Alien Logic, `fixtures/alien-logic/intro.plan.json` (#3781) | DOS installers and games that EXEC programs and end processes, with no `builtin_windows` line, so the default applies | none: the 32 and 11 stops draw the same with `builtin_windows=auto` and `builtin_windows=false` | yes |
| | Warhammer 40,000: Chaos Gate `fixtures/chaos-gate/intro-menu.plan.json`, 200000 (#4152) | at start it walks directories, the system directory among them, with FindFirstFileA and FindNextFileA in two loops; each loop gets two more entries when the system directory shows the built-in MSACM32's two codec files | `[W32]` `KERNEL32.FindNextFileA` "more" counts at 004D9824 and 004D90D6: 2626 on the branch, 2624 on main | yes |

Doesn't reach:

- Selectors: Castle of the Winds 1, Mah Jongg, Kye, Klotz, Jewels free
  nothing then allocate (#2283).
- `ExitWindows`: only the WinG SDK's setup calls it, and only on Windows
  3.x (#2239).
- TOOLHELP: WinRoids, the Lemmings for Windows demo setup, the WinG
  SDK's WINGBUG and _MSTEST call only `TimerCount`, `MemManInfo`,
  `SystemHeapInfo` (#2233).
- mmio: no other 16-bit program at hand calls `mmioOpen` (#2319).
- COMPOBJ: no 16-bit program at hand asks for a registered class.
  Civilization II's own AVIFILE did (#2302), but since #2328 the
  built-in AVIFILE takes its place, and goes to AVIFIL32 without COMPOBJ
  or STORAGE (from the code, `src/win16/vfw.rs`).
- Based selectors (SetSelectorBase): Grom doesn't call it (#2558).
- GetWinFlags: the SimTower demo's setup doesn't call it (#2650).
- KERNEL32's global atoms: the WinG SDK's setup talks DDE with Program
  Manager through the 16-bit atom table, which Program Manager uses for
  16-bit programs (#2591).
- 16-bit to 32-bit flat thunks (SL01): besides Great Adventures: Pirate
  Ship (above), only GeoSafari Animals, the program #2558 is for, calls
  them. Its targets take no pointer that the thunk fixes, and its log
  has no UnMapSLFixArray (#3195).
- PrintDlgA: the other Win32 programs at hand that import it are
  registration programs (eReg, Activision's), which print a form of
  the player's personal details; none was run (#2613).

## Sound

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| Audio catch-up | Dark Sun II and Desert Strike `intro.plan.json`, 30000, and Prehistorik 2 `level1-start-det10000.plan.json`, 10000 | S3 setups, SB16 with a GUS configured in Desert Strike and disabled in the other two | `fixtures/probe-audio-clock` counts PIT clock reads and hashes mixed samples | yes |
| Sound Blaster, OPL, GUS, General MIDI (DOS) | The game suite | SB 2.0, SB Pro 2, SB16, Gravis Ultrasound, General MIDI, the PC speaker and the Disney Sound Source, with blessed sound hashes | `/api/status` `audio.peak`; a capture compared between builds; `/api/profile` zones `sb.dma`, `gus.advance`, `audio.synth` | yes |
| | The Ultimate Doom (`ultdoom-game-*.conf`; the title on an SB16, E1M1 on a GUS) | one game on SB16 with OPL and General MIDI, GUS, SB Pro 2, SB 2.0, AdLib, PC speaker | as above | yes |
| | Prehistorik 2 `title-music-start.plan.json` (#424, #1732) | SB DMA: the title music's first block at 2967.7 ms | as above | yes |
| | Covert Action and Utopia, `--cycles 3000` (#1694, #1558, #1555) | OPL, synthesized while silent | as above | yes |
| | Knights of Xentar `title-newgame.plan.json` | an SB16 driven as an SB Pro; voice playback gates Enter | as above | yes |
| | Ishar: Legend of the Fortress `fixtures/ishar-1/start.plan.json`, 3000 | DOS SVGA 320x200 with SB16/Ad Lib intro fanfare and numpad language menu | `/api/status` `audio.peak` | yes |
| | Ishar 2: Messengers of Doom `fixtures/ishar-2/start.plan.json`, 3000 | DOS SVGA 320x200 with SB16/Ad Lib sound and numpad language/music menus | `/api/status` `audio.peak` | yes |
| | Ishar 3: The Seven Gates of Infinity `fixtures/ishar-3/start.plan.json`, 20000 | 32-bit DOS extender (`push cs; pop ss` reflector), `ishar3-disk-speed-div-zero` on default `hard_disk_speed=maximum`, SB16 8-bit single-cycle DMA (`0x14`), FMV intro | `/api/status` `audio.peak` | yes |
| | Crystals of Arborea `fixtures/crystals-of-arborea/start.plan.json`, 3000 | EGA 320x200 16-color (mode 0Dh) with PC speaker SFX via PIT channel 0 | `/api/status` `audio.peak` | yes |
| | Waterworld, a fight in mission 1; Warlords II, turn 1 of a random game; The Jungle Book, level 1 | GUS | as above | yes |
| | Dark Universe, the bridge | General MIDI | as above | yes |
| | Alien Legacy `fixtures/alien-legacy/install-solar.plan.json`, 60000 | Miles AIL 3.02 under DOS/4GW: SETSOUND detects the GUS and the SB16, then the game plays its MIDI music on the GUS (`ULTRA.MDI`) and its speech on the SB16 (`SB16.DIG`) | as above | yes |
| | Elvira, `scripts\fix-1703\` (`sbtype=gb`) | the only CMS / Game Blaster scene | as above | yes |
| | Civilization 474.03 (CD) `fixtures/civilization/cd-save.plan.json`, 10000 | the game's Roland MT-32 driver (`RSOUND.CVL`) on the MPU-401, played on the Ultrasound patches with no MT-32 ROMs: 1 to 23 sounding voices at the opening's stops (a228473d) | `/api/status` `audio.midi_voices` | yes |
| DirectSound vtables | Warhammer: Dark Omen `fixtures/warhammer-dark-omen/cpu-tutorial.plan.json`, 150000 | startup through the CPU tutorial | `[W32]` `DSOUND.IDirectSound_CreateSoundBuffer`, `DSOUND.IDirectSoundBuffer_Play` | yes |
| DirectSound | Omikron's name entry, 200000 (#1225) | | an audio capture of both builds | yes |
| | LEGO Racers 2 (Windows CD), `fixtures/lego-racers-2/startup.plan.json`, 150000 | The game imports DSOUND.DLL ordinal 11 and reaches its main menu with music | `[W32]` `DirectSoundCreate8`, buffer creation and locks; `audio.peak` | yes |
| | Star Wars: Anakin's Speedway, `fixtures/anakin-speedway/driving/driving.plan.json`, 120000 | Streaming audio and changing pan while the pod drives: 8,941 position queries, 389 buffer locks and 191 pan changes from power-on to 94 s (`00cebe310`) | `[W32]` `IDirectSoundBuffer_GetCurrentPosition`, `Lock` and `SetPan`, including "more" lines; mixed audio peak | yes |
| | Rage Rally | | as above | yes |
| | Deadlock II: Shrine Wars (CD), `fixtures/deadlock-2/tutorial-chat.plan.json`, 100000 (#2622) | Smacker's sound and the game's: 19 `CreateSoundBuffer` and 1,799 buffer locks in 200 s, with 256 `waveOutWrite` beside them (f4c8e5f1) | `[W32]` DSOUND and `waveOut*` calls; `audio.peak` | yes |
| | Diablo (CD, 2000 rerelease), `fixtures/diablo/tristram.plan.json`, 200000 (#2660) | the town's music and the hero's steps, mixed with the PC speaker silent: 22.4 million eighths of the speaker's level taken in by 75 s (188a4469) | `/api/stats` `audio.speaker_parts` and `audio.speaker_parts_held`; `fixtures/sound_capture.py` | yes |
| DirectSound, a tick with many buffers (`dsound::tick`) | MageSlayer `fixtures/mageslayer/demos.plan.json`, 200000 (#2995) | holds 2,680 buffers from 4 s to the end, with 1 to 8 playing and no notification positions: 53,588 ticks by 75 s (e4dd87b3d) | a probe build's count of ticks and buffers; `[W32]` `IDirectSound_DuplicateSoundBuffer` | yes |
| | Giants `beach-inland.plan.json`, 150000, and Hardcore 4x4 `race.plan.json`, 150000 (#2995) | few buffers that play and stop: sound streamed by its play position (Giants), effects on duplicated buffers (Hardcore 4x4) | `[W32]` `IDirectSoundBuffer_Play`, `Stop` and `GetCurrentPosition` | yes |
| General MIDI on the Ultrasound patches (Windows) | Sorry! (CD, 1998), `fixtures/sorry/four-computers.plan.json`, 200000 (#2660) | the game's MIDI music on `GusSynth`, with its wave sounds: 173 million voice frames by 229 s (188a4469) | `/api/stats` `audio.gus_synth`; `fixtures/sound_capture.py` | yes |
| waveOut and MIDI (16-bit) | Battle Beast (MIDI output and waveIn, #1780). Civilization II (waveOut, #2339) | | `[W32]` `waveOut*` and `mci*` calls | yes |
| CD music through MCI | MageSlayer `fixtures/mageslayer/demos.plan.json`, 200000 | 12 `mciSendCommandA` calls; track 2 plays in the Direct3D scene from 28 s (42aaf952) | `[W32]` `mciSendCommandA`; `/api/status` `audio.cd` has `"state":"playing"` | yes |
| | Amok (Windows) `fixtures/amok/level1-win.plan.json`, 150000 | 14 `mciSendCommandA` calls by 70 s; track 2 in the intro, track 5 in level 1 (f4c8e5f1) | as above | yes |
| | Magic: The Gathering - BattleMage `fixtures/mtg-battlemage/intro.plan.json`, 150000 | 235 `mciSendCommandA` calls by 175 s: it opens `cdaudio`, plays a track, stops it and polls its status (5e211026) | as above | yes |
| | Carmageddon II `fixtures/carmageddon-2/nice-beaver.plan.json`, 150000 | 36 `mciSendCommandA` calls by 62 s; track 4 in the menus, track 9 in the race (f60ed916b) | as above | yes |
| CD music through MSCDEX (DOS) | Alien Logic `fixtures/alien-logic/intro.plan.json`, 150000 | two `[MSCDEX] Play audio` requests: track 3 for the title and menu, track 6 for the opening film from 25 s (f4c8e5f1) | `[MSCDEX] Play audio` lines; `/api/status` `audio.cd` | yes |
| | Amok (DOS) `fixtures/amok/level1-dos.plan.json`, 150000 | the disc's audio tracks: 4 plays by 82 s, F9's pause and the play after it included (f4c8e5f1) | `[MSCDEX] Play audio` lines; `/api/status` `audio.cd` | yes |
| Mixer volumes (`mixer*`, Win32) | Magic and Mayhem `fixtures/magic-and-mayhem/installed/music-volume.plan.json`, 150000 | the Music slider in Preferences sets a mixer volume with `mixerSetControlDetails`, 28 calls by 26.3 s, and the CD music's peak is 315 with the slider at its lowest and 5839 at its highest (278ca8ae) | `[W32]` `mixer*` calls; the audio peaks of the scene's stops | yes |
| DirectMusic | Sanity: Aiken's Artifact (CD), `fixtures/sanity-aikens-artifact/main-menu.plan.json`, 200000 (#3730) | DMIME's performance, DMUSIC's port (CreatePort, Activate) and IKsControl, through which it sets the Waves reverb (16 bytes), and DMSTYLE's style and segments for the menu music: 46 MIDI voices at the main menu | `[W32]` `DMUSIC.*` and `DMIME.Performance_PlaySegment`; `/api/status` `audio.midi_voices` | yes |
| | LEGOLAND (English CD), `fixtures/legoland/startup.plan.json`, 100000 (#4344) | 2 directory scans, 213 object enumerations and 242 object lookups by Player Details; the introduction reaches Player Details | `[W32]` `DMLOADER.Loader_ScanDirectory`, `DMLOADER.Loader_EnumObject` and `DMLOADER.Loader_GetObject` lines, with the collapsed counts | yes |
| | No One Lives Forever GOTY, `fixtures/no-one-lives-forever/game-start.plan.json`, 200000 (#3730) | DMUSIC's port and IKsControl: the Waves reverb and the effects (4 bytes) | `[W32]` `DMUSIC.Ks_Property` | yes |
| ACM | Demolition Racer's WMA music through `msaud32.acm` on `installed-wma` (#2178) | Windows 98 SE's seven stock codecs listed before it | `[W32]` `acmFormatSuggest`, `OpenDriver`; `audio.peak` | yes |
| | Warhammer 40,000: Chaos Gate `fixtures/chaos-gate/intro-menu.plan.json`, 200000 (#2954) | the built-in drivers: `acmDriverEnum` and `acmDriverDetailsA` of all three at start, then, once the film ends at 60 s, 69 streams on the MS ADPCM codec's handle and 207 `acmStreamConvert` calls by 90 s (2ec1064b) | `[W32]` `acmDriverOpen`, `acmStreamConvert`; the audio peaks from 70 s on | yes |
| | Enemy Nations `fixtures/enemy-nations/start.plan.json`, 200000 (#3985) | the built-in drivers' standard formats: `acmFormatTagDetailsA` for the largest, `acmFormatEnumA` with WFORMATTAG, NCHANNELS, NSAMPLESPERSEC and WBITSPERSAMPLE for MS ADPCM (4 calls), and 2 `acmStreamOpen` from what it finds (f851e187d, 9a0139733) | `[W32]` `acmFormatEnumA`, `acmStreamOpen`; the audio peaks | yes |

Doesn't reach:

- ACM, no program that works on main gets past `acmFormatSuggest` to a
  driver for a format the built-in codecs don't take (#2178).
- acmFormatTagDetails and acmFormatEnum: Demolition Racer's
  `select-car-race` plan calls neither, and Test Drive 4 and Oni don't
  import them. Only Enemy Nations is known to call them (#2772).
- acmFormatEnum with ACM_FORMATENUMF_CONVERT or ACM_FORMATENUMF_SUGGEST:
  no program is known to ask for them; Enemy Nations doesn't (#3985).

## Video playback

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| Video for Windows: Microsoft Video 1 | Biosys's intro film from power-on, 200000 (#2200) | 24 `ICDecompress` calls (`vidc`/`MSVC`) | `[W32]` `ICLocate`, `ICDecompress` | yes |
| Video for Windows: Cinepak and Indeo | Outlaw Racers `intro-film.plan.json` (#2200) | Cinepak through `AVIStreamRead` and `ICDecompress` | `[W32]` `ICDecompress`, `ICDecompressEx`; the films' frames | yes |
| | Leadfoot's intro films (#2220), `fixtures/leadfoot/glide-race.plan.json` | Indeo 5 through `ICDecompressEx` into 16 bits, doubled to fill the DIB; sends `ICM_DECOMPRESS_SET_PALETTE` with 0 first (#3948) | as above, and `[W32]` `ICSendMessage` with 401Dh | yes |
| | Civilization II: Test of Time, `fixtures/civilization-2-test-of-time/intro.plan.json` (#3942) | the only Indeo 5 at 8 bits: `ICM_DECOMPRESS_GET_PALETTE` and `_SET_PALETTE`, then `ICDecompressEx` into an 8-bit DIB | `[W32]` `ICSendMessage` with 401Eh and 401Dh; the films' colours | yes |
| | Civilization II's `OPENING.AVI` and `LOSER.AVI` (#2357) | the only Indeo 4 at 8 bits | as above | yes |
| | Rent-A-Hero (#751, #1151) | Indeo 5 films of a custom size | as above | yes |
| | Wizardry 7 Gold `story-movie.sh`, `cinepak8-reference\` | Cinepak at 8 bits, compared with Windows 98 SE | as above | yes |
| | A Fork in the Tale `fixtures/a-fork-in-the-tale/directx.plan.json` (#1153, #3836) | the only Indeo 3 at 8 bits: `ICDecompressEx` into an 8-bit DirectDraw surface, the frames doubled | as above | yes |
| Video for Windows: `ICM_SETSTATE` and Indeo 4's transparency | Civilization II: Multiplayer Gold Edition's heralds (#2555) | the only Indeo 4 films with a transparency plane; the 2Ch structure with flags 80000004h, then frames through `ICDecompressEx` at 8 bits | `[W32]` `ICSendMessage` with 5001h; the heralds' frames | no |
| | Civilization II: Multiplayer Gold Edition, `fixtures/civilization-2-multiplayer-gold/intro.plan.json`, 112500 (#2555) | the 2Ch structure with flags 0, and the 70h one; no transparency plane | `[W32]` `ICSendMessage` with 5001h | yes |
| | Civilization II's intro (#2555) | 16-bit `ICM_SETSTATE` with structures of 28h and 54h bytes | `[W16]` `MSVIDEO.ICSendMessage` with 5001 | yes |
| Video for Windows: Win16 codec lookup and messages | Civilization II, `fixtures/civilization-2/load-dialog.plan.json`, 150000 (#4267) | the intro locates IV41, sends decompression messages and closes the codec | `[W16]` `MSVIDEO.ICLocate`, `_ICMessage` with 403Dh, 403Ch and 403Eh, then `ICClose` | yes |
| Video for Windows: Indeo 4 dithered to a palette the program gives | Civilization II: Multiplayer Gold Edition's High Council and heralds (#2606) | the only program known to give Indeo 4 another palette with `ICM_DECOMPRESS_SET_PALETTE`; its intro gives back the codec's own | `[W32]` `ICSendMessage` with 401Dh; the advisors' and heralds' frames | no |
| Video for Windows: Win16 codec registration | Mario Teaches Typing 2, `fixtures/mario-teaches-typing-2/launcher.plan.json`, 150000 (#4267) | installs a function for a custom type and removes it on quit, once each from power-on to 25760 ms with #4267 | `[W16]` `MSVIDEO.ICInstall` and `MSVIDEO.ICRemove` both return 1 | yes |
| Video for Windows: ICInfo | Star Wars: Galactic Battlegrounds, `fixtures/star-wars-galactic-battlegrounds/start-films.plan.json`, 150000 (#3878) | asks `ICInfo(vidc, iv50)` by FourCC before its intro films; its install has no SYSTEM.INI, so it takes the built-in codecs' path only. Close Combat (#3876) lists the codecs by index with a `[drivers32]` codec, but fails on main | `[W32]` `MSVFW32.ICInfo` | yes |
| Video for Windows: sound through `AVIStreamRead` | Civilization II: Multiplayer Gold Edition, `fixtures/civilization-2-multiplayer-gold/intro.plan.json`, 112500 (#2454) | the intro's PCM sound, with `dwSampleSize` 0; the game counts samples in blocks | `[W32]` `AVIStreamRead` of the sound stream; `audio_peak` | yes |
| | ACM 1918, `fixtures/acm-1918/intro.plan.json`, 200000 (#2454) | the intro's PCM sound, with `dwSampleSize` 4 (the block align): 209 reads, the last 13 of 0 samples at the end | as above | yes |
| DirectShow | Magic & Mayhem's movies (QUARTZ, AMSTREAM, Indeo 4, #531); Submarine Titans' movies (#755, #761); Beetle Crazy Cup's AMSTREAM movies; the Indeo 5 codec's `DllRegisterServer` (`IFilterMapper2`, #2188) | | `[W32]` QUARTZ and AMSTREAM calls | yes |
| | UltraFighters, `fixtures/ultrafighters/training-flight.plan.json`, 150000 (#3551, #3553) | takes a multimedia stream's graph (`GetFilterGraph`) and sets its default audio renderer's volume through IBasicAudio, once for each film; the intro film's pictures through a DirectDraw stream, 1650 flips by 110 s, and its MS ADPCM sound through `AMMSF_ADDDEFAULTRENDERER`, audio peaks up to 32768 (cc9f8a56) | `[W32]` `AMSTREAM.MMS_GetFilterGraph`, `QUARTZ.Audio_put_Volume`; `activity.flips` and the audio peaks to 110 s | yes |
| | Formula 1 (1997), `fixtures/formula-1/title-menu.plan.json`, 150000 (#3827) | renders its intro film into a filter graph, gives the video window to its maximized window and back with put_Owner, and releases the graph, whose video window is the active one; then calls ShowWindow(SW_SHOWMAXIMIZED) on its window. Magic and Mayhem's `installed/battle` reaches the graph's last Release only for its check graph, which has no video window (#3827) | `[W32]` `QUARTZ.Window_put_Owner` and the graph's `QUARTZ.Release` returning 0 | yes |
| MCI devices | Memphis Math's opening, Outpost's FLC films through an installable driver (#2226, #1388). The Magic School Bus (16-bit MCI, #2332). Wizardry 7 Gold's MCIAVI probe tests | | `[W16]`/`[W32]` `mciSendCommand` | yes |
| | Men in Black: The Game, `fixtures/men-in-black/hallway.plan.json`, 30000 (#2561) | the films through `MCIWndCreateA` | `[W32]` `MSVFW32.MCIWndCreateA` (16 lines) | yes |
| QuickTime playback through DirectDraw | Star Wars Pit Droids, `fixtures/pit-droids/intro.plan.json`, 120000 | QuickTime 4.0.2 draws the intro at 640x480x16, 617 surface locks and 617 unlocks through 95 s (`00cebe310`) | `[W32]` `DDRAW.Surface_Lock` and `Surface_Unlock` from `QUICKTIME.QTS`, the film's frames and audio peaks | yes |
| Smacker and Bink | Railroad Tycoon II's Smacker intro (through GDI and DirectDraw), 60000 (#2121) | | the films' frames | yes |
| | Deadlock II: Shrine Wars (CD), `fixtures/deadlock-2/tutorial-chat.plan.json`, 100000 (#2622) | SMACKW32 decodes into DIB sections (`SmackToBuffer`) and the game copies the frames with GDI only: the intro's films to 130 s, the advisors' films from 160 s | `[W32]` `GDI32.BitBlt`; the films' frames | yes |
| | Rage of Mages (`SMACKW32` through `LoadModule`); Zanzarah's and Demolition Racer's Bink movies; Witchaven's Smacker intro (no plan yet) | | as above | yes |
| QuickTime 3.0.2 | The Gungan Frontier v1.0, `fixtures/the-gungan-frontier/training-opening.plan.json`, 150000 | the training film through the QuickTime runtime installed from the disc, in 640x480x16: `QUICKTIME.QTS` makes 483 DirectDraw surface locks in the first 140 s (09381f1a7) | `/api/win32` lists `QUICKTIME.QTS`; `[W32]` `DDRAW.Surface_Lock` from that module's code | yes |

Doesn't reach:

- Indeo 4: no other installed game has Indeo 4 films (#2357).
- `ICLocate`/`ICOpen`: no other program asks for Cinepak or Indeo
  (#2200).
- ICInfo: Outlaw Racers' films go through `ICLocate` and call no
  ICInfo; Age of Empires II's and Civilization II: Multiplayer Gold
  Edition's programs don't import it (#3878).
- MCI_PUT and MCI_WHERE of a digitalvideo device's window: only Close
  Combat (`fixtures/close-combat/start-films.plan.json`) sends them.
  Men in Black and Star Wars: Galactic Battlegrounds play through
  MCIWnd, which sends neither, and no other run on the machine had them
  (#3886).
- MSVFW32's 8-bit output: no program asks for it; Biosys, Outlaw Racers
  (RGB555) and Leadfoot (RGB565) take other paths (#2328).
- Sound through `AVIStreamRead`: Outlaw Racers reads its films that way,
  but none of the nine installed ones has a sound stream, from reading
  their headers (#2454).

## Input, networking, files, registry, COM

| Area | Program and scene | Why it fits | Reached | Det. |
|---|---|---|---|---|
| Where a Win32 process's command line and database are (`loader.rs`): every Win32 program | Shogo: Mobile Armor Division, its `briefing` scene (no plan in the repository yet), 150000 (#3750) | `GetCommandLineA` and fs:[30h], and the private reservations after the block, which move with it | `[W32]` `GetCommandLineA` | yes |
| A process's standard handles (GetStdHandle, GetStartupInfoA, the C runtime's descriptors 0 to 2) and what CreateProcess passes a child | No One Lives Forever `fixtures/no-one-lives-forever-goty/menu-1600.plan.json`, setup `toadforce`, 200000 (#4111) | its GUI launcher, `NOLF.EXE`, started by DOS, starts the GUI `LITHTECH.EXE` with CreateProcessA and no STARTF_USESTDHANDLES; both and their DLLs ask for the three handles (126 calls) | `[W32]` `KERNEL32.GetStdHandle` | yes |
| A Win32 console's title when CreateProcess starts an inheriting console child | Open Watcom C/C++ 2.0 `fixtures/open-watcom/compile.plan.json`, setup `builtin`, 100000 (#4294) | WCL386 starts the console WCC386 child with default creation flags. Both exit 0 and the compiler writes a 281-byte object. | `[W32]` `CreateProcessA` and `Started WCC386.EXE` | yes |
| DirectInput | Beetle Crazy Cup `urock-race` (#2273) | 2 `DirectInputCreateA`, 2 `CreateDevice`, 225 `GetDeviceState` | `[W32]` DirectInput calls | yes |
| | Project IGI `m1-play-800` | the mouse by DirectInput, motion only | as above | yes |
| | Shipwreckers! `fixtures/shipwreckers/harbour.plan.json`, 150000 | buffered input: two devices with `DIPROP_BUFFERSIZE`, read with 2,116 `GetDeviceData` calls to `menu`+30 s; the plan's keys drive the menus and the ship (a228473d) | as above | yes |
| | Rage Rally `fixtures/rage-rally/goldstone-race.plan.json` | relative mouse, read with `GetDeviceData` only: 140 calls and no `GetDeviceState` in the scene (c6d431a4) | as above | yes |
| | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#2684) | the intro film's frame wait calls `timeGetTime` and `GetDeviceState` on the keyboard and the relative mouse in every pass: to `level`+8 s, 3.57 billion instructions run and 0.33 billion skipped on main (c6d431a4), 1.14 billion run and 2.77 billion skipped once the idle skip goes through `GetDeviceState` | `/api/stats` `idle_skip` (`proofs`, `skipped`); `[W32]` DirectInput calls | yes |
| | Men in Black `fixtures/men-in-black/hallway.plan.json` | doesn't fit: no DirectInput call in the scene (c6d431a4) | as above | yes |
| DirectInput's keyboard: its keys and their names (GetObjectInfo, EnumObjects, DIPROP_KEYNAME) | Heavy Gear II `fixtures/heavy-gear-2/instant-action.plan.json`, 150000 (#4520) | builds its key bindings from `BINDINGS.DEF` by the names GetObjectInfo gives a DirectInput 5 keyboard ("Numpad 8", "Up Arrow", "Escape"); the plan's keypad 8 and Escape work only with those names | the gear walking at the `instant-action+33000` stop and the mission menu at `instant-action+37000` | yes |
| | Galapagos `fixtures/galapagos/menu-open.plan.json`, 150000 (#4520) | its keyboard by `GetDeviceState` (about 242,800 calls to the end of the scene, counting the log's "more" lines, beside about 53,700 for the mouse) and the plan's Escape through it; a change to the keyboard's list of keys moves the places of its data. Main and #4520 gave identical runs (5a8e4794, 965ffcd44) | `[W32]` `DINPUT.DID_GetDeviceState` | yes |
| A DirectInput device losing the foreground (`poll::check_foreground`, DIERR_INPUTLOST) | Formula 1 (1997), `fixtures/formula-1/title-menu.plan.json`, 150000 (#3813) | its keyboard, acquired non-exclusively in the foreground, is lost when the intro film's window takes the foreground; the game reacquires on DIERR_INPUTLOST. Galapagos `menu-open` and Beetle Crazy Cup `urock-race` don't fit: every `GetDeviceState` succeeds there, as no device loses the foreground (8ffc1f2c4) | `[W32]` `DID_GetDeviceState` returning 8007001E or 8007000C | yes |
| DirectInput `Poll` | none found (#2712) | Rage Rally `goldstone-race`, Beetle Crazy Cup `urock-race`, Galapagos `menu-open` and Project IGI's `explore.plan.json` call no `Poll` (2dd834f2); deterministic runs have no joystick unless the setup sets `[joystick]` | `[W32]` `DID_Poll` lines | yes |
| USER32's key names (GetKeyNameTextA) | Age of Empires II: The Conquerors `fixtures/age-of-empires-2/aoc-menu.plan.json`, 150000 (#3773) | names Ctrl, Alt and Shift (scan codes 1Dh, 38h, 2Ah, 13 calls each) and 34h as it starts; none of them is a name Windows 98 SE's table changed, nor an extended key | `[W32]` `USER32.GetKeyNameTextA` with its "more" lines | yes |
| | Command & Conquer: Tiberian Sun `fixtures/tiberian-sun/keyboard-options.plan.json`, 200000 (#3773) | its Keyboard options dialog's hot key controls draw the keys' names: K, G, and Num Lock pressed on the keyboard | the boxes' text in the plan's pictures | yes |
| DOS keyboard: keystrokes of make codes a program reads from port 60h | The Ultimate Doom, the menu, a new game, walking and quitting to the prompt, 30000 (#2626) | its own protected-mode INT 09h handler takes every make code and never chains | a breakpoint on the BIOS's INT 09h handler (linear F1320) doesn't fire for keys in the game, and fires at the prompt | yes |
| | Ultima VII Part Two: Serpent Isle, `fixtures/serpent-isle/start.plan.json` (#2626) | Esc through the BIOS's INT 09h, from `INTRO.EXE` back to `MAINMENU.EXE` | INT 09h at the ROM's handler in `/api/ivt` at every stop | yes |
| DOS mouse driver (INT 33h), the event handler from IRQ 12 | Aliens: A Comic Book Adventure `fixtures/aliens-a-comic-book-adventure/second-run.plan.json`, 100000 (#2632) | the handler called through IRQ 12 while a VCPI extender runs, the game ended and started again | `/api/status` `pic.imr` and `pic.irr`; the picture at 102 s | yes |
| | Ultima VIII `fixtures/ultima-viii-pagan/second-run.plan.json`, 100000 (#2632) | the handler called through IRQ 12 while Phar Lap's extender runs in protected mode; the game quit and started again | `/api/ivt` INT 74h (F000:1600 while the driver has it); `/api/status` `pic.imr` and `pic.irr`; the picture at 260 s | yes |
| | Ultima VII Part Two's menu (`MAINMENU.EXE`), quit with Alt-X and started again, 14000; no plan yet (#2632) | a real-mode event handler, entered directly: the driver never takes INT 74h | `/api/ivt` INT 74h stays F000:11A0 | yes |
| | Ultimate Domain `fixtures/ultimate-domain/new-game.plan.json`, 50000 | a real-mode event handler in v86 mode under the built-in EMS monitor, entered directly: clicks on the options screen and the map | a breakpoint at 2162:03E5 (linear 21A05) fires on a mouse event, with the event's AX, CX and DX (checked live at 77c2c456); `/api/ivt` INT 74h stays F000:11A0 at every stop | yes |
| DirectPlay | Sorry!'s LAN host (#2267) | | `[W32]` `DirectPlayEnumerate`, `EnumConnections` | yes |
| | Enemy Infestation, the choice of the IPX host, the Outbreak lobby over IPX and the TCP/IP address | IPX and TCP/IP lobbies | as above | yes |
| | Enemy Infestation, two instances in one LAN room (`lanhost` on the host, `lan` on the other), TCP/IP on both: Multiplayer 01 hosted on one, found and joined from the other, started, and left by each (#2620) | a session across instances, from the lobby into the game and out | `[DPLAY] A session was made` on the host, `[DPLAY] Joined a session` on the other | no |
| | Zax's multi-player menu (DirectPlay 8, #1574); Magic & Mayhem: The Art of Magic (DPNET, #1247); Drakan's DirectPlay 6.1a package (#2157) | | as above | yes |
| Winsock | Worms 2 `fixtures/worms-2/offline-winsock.plan.json`, 80000 (#3544) | Starts Winsock 1.1 and resolves the local address with no room | `[W32]` `WSAStartup`, `socket`, `gethostname`, `gethostbyname` | yes |
| | Space Empires IV Gold 1.60 `fixtures/space-empires-iv-gold/menu.plan.json`, setup `voodoo3`, 150000 (#4810) | Requests two small unconnected stream handles and two datagram sockets before the single-player menu | `[W32]` `WSOCK32.socket`, first stream open fails before #4810 | yes |
| | `fixtures/probe-winsock-eventselect`, WSEVSEL.EXE, built-in Windows 98 SE, 150000 (#4810) | WS2_32 loopback datagrams with both window and event notifications | `[W32]` 19 `socket`, 104 `WSAEventSelect`, 42 `WSAAsyncSelect`, 65 `closesocket` | yes |
| | Lemmings Paintball, two guests using [Start LAN](../fixtures/lemmings-paintball/README.md#two-players-on-lan) (#3544) | Discovers a peer, joins the same match and pauses it from either guest | `[W32]` `WSAAsyncSelect`, `sendto`, `recvfrom`, `recv`; `/api/net` relay frame counts | no |
| IPX through the LAN relay | DOOM [two-player E1M1](../fixtures/doom/README.md#scene-two-players-over-ipx), 30000 (#3544) | Two guests reach and play a map using the DOS IPX driver and shared tunnel | `/api/net` IPX receives and relay frames | no |
| DOS and Win32 file calls, overlay drives | Beetle Crazy Cup `urock-race`, 150000 (#2258) | `CreateFileA`, `GetFileSize`, `ReadFile`, a `WriteFile` into the overlay | `[DOS] Open File` and `[W32]` lines in the log | yes |
| | Oni `fixtures/oni/training.plan.json`, setup `toadforce`, 200000 (#4245) | Invalid-handle writes with a byte count pointer during startup | `[W32]` `KERNEL32.WriteFile(FFFFFFFF,` returning zero | yes |
| | Knights of Xentar `title-newgame.plan.json`, 20000 (#2258) | DOS opens, found and missing; `KXV_TEMP.$$$` rewritten while playing | as above | yes |
| | Prince of Persia 3D (#2270) | the only `\\.\VWIN32` open | as above | yes |
| | Civilization 474.03 (CD) `fixtures/civilization/cd-save.plan.json`, 10000 | a save on the CD-ROM drive: the create of `d:CIVIL0.map` is refused with 05h, the game says the map file couldn't be written and goes on, then saves on C: (a228473d) | `[DOS] Create File` lines in the log | yes |
| LZ32 and KERNEL32 LZCopy and CopyLZFile return counts | Carmen Sandiego USA stock CD's QuickTime 2.1.2 installer, `fixtures/where-in-the-usa-is-carmen-sandiego/quicktime-install.plan.json`, 100000 (#3525) | writes raw intermediate outputs below and above 64 KiB; the QuickTime Success dialog remains identical | `[W32]` LZCopy returns, QTW32.CPL size and hash | yes |
| | Lemmings Paintball stock CD, `fixtures/lemmings-paintball/setup.plan.json`, 100000 (#3525) | the second LZ copy writes a 628,224-byte InstallShield intermediate file; main reports an error instead of its full count | `[W32]` LZCopy returns and Error 104 versus InstallShield Welcome | yes |
| Times of host files the guest writes (`HostFile`'s written time) | Civilization 474.03 (CD) `fixtures/civilization/cd-save.plan.json`, 10000 (#3377) | DOS writes `CIVIL0.SVE` and `CIVIL0.MAP` on a copied host drive: the branch dates them 1994-12-01 12:01:58, the machine's clock, where main gave the host's | the host files' modification times after the run; the pictures and instructions at every stop | yes |
| | Stratosphere `fixtures/stratosphere/setup.plan.json`, 150000 (#3377) | InstallShield 5 writes `_INS576._MP`, `ZDATAI5.DLL` and `_WUTL50.DLL` to `C:\WINDOWS\TEMP` in the overlay through Win32: dated 1998-06-01 12:00:00 by the branch; the files it extracts keep the times it sets | as above | yes |
| INT 21h AX=4400h, a handle's device information | Civilization `fixtures/civilization/new-game.plan.json`, 10000 (#3750) | the C runtime asks for handles 0 to 5 as `CIV.EXE` starts | a breakpoint at the INT 21h vector's handler with AX=4400h | yes |
| INT 21h AH=47h, get current directory: real mode, the DPMI host's and Win16's copies | Civilization `fixtures/civilization/new-game.plan.json`, 10000 (#3208) | real-mode AH=47h as the game starts | a probe build's log line in the handler (none in main); the picture and the answers at every stop | yes |
| | Memphis Math `fixtures/memphis-math/install-dialog.plan.json`, 20000 (#3208) | the Windows 3.1 installer's AH=47h through Win16's translation, and real-mode ones | as above | yes |
| | Alien Legacy `fixtures/alien-legacy/install-solar.plan.json`, 60000 (#3208) | real-mode AH=47h from the installer only: DOS/4GW's game makes none through the DPMI host in the scene | as above | yes |
| Registry | The DirectX 3 and 5 setups of Amok's CD menu and Beasts and Bumpkins' SETUP.EXE (#2245) | | `[W32]` `Reg*` calls | yes |
| | Star Wars Jedi Knight: Dark Forces II, CD install, `JEDI.EXE` launcher from power-on, built-in 98 SE, Voodoo3 software, Pentium II, 64 MB, 80000 (#3542) | opens HKLM keys and queries their values in five calls by 15 s; the launcher matches with printer registration enabled | `[W32]` `RegOpenKeyExA` and `RegQueryValueExA`; the 15 s launcher frame | yes |
| | Rage Rally (imports `RAGERALY.REG` with REGEDIT); Demolition Racer `installed-wma` (the ACM key); Memphis Math `install-vfw.plan.json` (`regedit /s`, #1816) | | as above | yes |
| | Cyberswine, `fixtures/cyberswine/intro.plan.json`, 100000 (#2535) | the player sets values such as `Scene` and closes the key after each set: 2097 whole writes of `REGISTRY.REG` in 75 s on main (54be48dc) | `[W32]` `RegSetValueExA` and `RegCloseKey`; the writes counted with the README's patch | yes |
| | ACM 1918, `fixtures/acm-1918/intro.plan.json`, 200000 (#2535) | 2 writes of `REGISTRY.REG` on main: a new key, then a new value | as above | yes |
| | Civilization II: Multiplayer Gold Edition, `fixtures/civilization-2-multiplayer-gold/setup.plan.json`, 112500 (#2535) | 11 `RegSetValueExA`, 33 `RegCloseKey` and 10 writes of `REGISTRY.REG` on main | as above | yes |
| The built-in registry's seed: the display's DPI values and WindowMetrics | Rowan's Battle of Britain, `fixtures/battle-of-britain/replay-dialog.plan.json`, 200000 (#3755) | reads `DPILogicalX` from HKEY_CURRENT_CONFIG and `ScrollWidth` and `ScrollHeight` from WindowMetrics, unchecked, and sizes the briefing's columns and the Replay message box by them (ab752199a) | `REGISTRY.REG` in the overlay after the run; the briefing and Replay shots | yes |
| | Carmageddon II `fixtures/carmageddon-2/nice-beaver.plan.json`, 150000 (#3755) | its launcher uses the registry, so the seed is in its `REGISTRY.REG`; the pictures don't change with the new values (ab752199a) | as above | yes |
| WinHelpA (the built-in help viewer) | Chaos Overlords 1.1 (GOG, unwrapped), `svga_voodoo3`, `pentium_ii`, 64 MB, `cycles=auto`: the intro skipped with clicks, then Help > Help Topics at the title; no plan yet (#2724) | `WinHelpA(HELP_FINDER)` from its menu opens the viewer over the game's window, which it doesn't raise again (d7ac3e6d) | `[W32]` `WinHelpA`, and the viewer's `SetTimer` and `KillTimer` | no |
| WIN.INI (GetProfileString) and the printer's lines | This Means War! from power-on, its `installed` copy with an overlay, `svga_s3`, `pentium`, 32 MB, `windows_color_depth=8`, 30000, 90 s (#2586) | two `GetProfileString` calls of WIN.INI at start, both answered with 4 characters on main and with the printer; not of `[windows] device`, since the answer would have the printer's 30. The game ends with a fault in LITLWARS at about 20 s on both builds | `[W16]` `KERNEL.GetProfileString` and its `[W32]` line | yes |
| Numbers in profile files (GetPrivateProfileIntA, GetProfileIntA) | Jane's Longbow Gold `fixtures/longbow-gold/exit-base.plan.json`, setup `windows` (#3776) | 57 `GetPrivateProfileIntA` calls by 18 s, of decimal values | `[W32]` `KERNEL32.GetPrivateProfileIntA` lines | yes |
| | Star Wars: Force Commander's setup `fixtures/star-wars-force-commander/install.plan.json` (#3776) | `InstallSizeN = 0x07` in `SETUP.INI`, hexadecimal: no files copied on main | `[W32]` `KERNEL32.GetPrivateProfileIntA` lines | yes |
| Named profile cache flush | Wages of War `fixtures/wages-of-war-installed/intro.plan.json`, setup `voodoo3-desktop`, 100000 (#3522) | two calls in the intro with a filename and NULL section, key and value | `[W32]` `WritePrivateProfileStringA` arguments and return values | yes |
| COM and OLE (Win32) | The Art of Magic's CD setup (InstallShield, a local server) (#2176) | 2212 OLE32 calls, 86 through proxies; no call of the Running Object Table in its first 90 s, to its copy (#3617) | `[W32]` OLE32 call counts | yes |
| `CoCreateInstance` of built-in classes, StdPicture and StdFont | Montezuma's Return's Sold Out disc menu, `fixtures/montezumas-return/disc-menu.plan.json`, 150000 (#3722) | Visual Basic 5's runtime loads each button's picture with `OleLoadFromStream`, which asks for StdPicture with `CoCreateInstance` and context 15h: two calls by 40 s, `REGDB_E_CLASSNOTREG` on main ab752199a | `[W32]` `OLE32.CoCreateInstance` and `OleLoadFromStream` lines | yes |
| | Carmageddon II `fixtures/carmageddon-2/nice-beaver.plan.json`, 150000 (#3722) | its launcher makes one object with `CoCreateInstance` and context 7 (S_OK) as it starts | as above | yes |
| | doesn't fit: Outlaw Racers' Visual Basic 5 front end (`D:\SETUP95.EXE`) to its Acrobat Reader question, 45 s (#3722) | no `CoCreateInstance` and no `OleLoadFromStream`: its pictures come through `OleLoadPicture` | as above | yes |
| The Running Object Table (`moniker.rs`) and OLEAUT32's active objects | Rage Rally's CD setup (InstallShield 7), `machine=svga_voodoo3`, `pentium_ii`, 128 MB, an empty C: under an overlay, `SETUP.EXE` twice from `[autoexec]`, Enter at 30, 40, 50 and 60 s, 150000 (#2176, #3617) | the first `SETUP.EXE` installs Windows Installer and ends asking for a restart; the second starts IDriver, which registers in the table (CreateFileMoniker, `IRunningObjectTable_Register`), and reaches the wizard's destination page by 120 s | `[W32]` `IRunningObjectTable_Register` | yes |
| ExitWindowsEx: which windows are asked and told, and the restart | Amok's DirectX 3 setup, `fixtures/amok/dxsetup.plan.json` with OK clicked at (320, 268) at 40 s and a shot at 60 s, setup `voodoo3` (#3873) | DXSETUP.EXE calls ExitWindowsEx(EWX_REBOOT) from the restart prompt; its windows accept, and the restart replaces its system files through WININIT.INI | `[W32]` `USER32.ExitWindowsEx(00000002, 00000000)`, then "Boot: Windows restarts" and the "replaced" lines | yes |
| | Command & Conquer: Tiberian Sun `fixtures/tiberian-sun/skirmish.plan.json`, 200000 (#3617) | RegisterActiveObject twice as it starts | `[W32]` `OLEAUT32.RegisterActiveObject` | yes |
| | Black & White `prologue` (#2176) | 25 in-process | as above | yes |
| | Outlaw Racers' Visual Basic 5 front end (#2208) | OLEAUT32 | as above | yes |
| Calls to another thread's single-threaded apartment, a proxy's last Release, CoUninitialize | Myth III's CD setup (InstallShield 6), `D:\INSTALL\SETUP.EXE`, Typical, to its end, `svga_toadforce`, 112500 (#2869) | the engine's user interface object lives in a thread of its own and is called from the copying thread, which pumps no messages: about 29,600 calls in another apartment, with objects passed in on the caller's stack | `[W32]` "OLE32: method ... in another apartment" lines | yes |
| | The Art of Magic's CD setup (InstallShield 6), to its Finish page, 112500 (#2869) | the same object in a thread of its own, beside the engine's local server in another process: about 66,400 calls in another apartment | as above | yes |
| `ITypeInfo::Invoke`'s types of interface pointers | The Art of Magic's CD setup (InstallShield 6), Next on each page through to its Finish page (#2801) | its script gets the engine's `ISetupWindowBillBoards`, a non-dual interface on IDispatch, through Invoke once, as copying starts | a probe build's log line where a non-dual IDispatch interface is typed | yes |
| | Star Wars Galactic Battlegrounds' CD setup (InstallShield 6), Install (#2801) | the same kind of getter, before the first page; main stops there | as above | yes |
| | Max Payne's CD setup (InstallShield 6), `DISK1\SETUP.EXE` to the copy (#2801) | doesn't reach it | as above | yes |
| OLEAUT32's VARIANT and SafeArray functions: VariantClear, VariantCopy, VariantCopyInd, VariantChangeType, SafeArrayCreate, Get and PutElement, Copy, Redim, Destroy | Rage Rally `fixtures/rage-rally/setup.plan.json`, 150000 (#3995) | InstallShield 7's script engine: 7,289 calls by 120 s (VariantClear 2,919, VariantCopy 2,197, SafeArrayGetElement 140, PutElement 70, VariantChangeType 50, SafeArrayCopy 24, VariantCopyInd 6); no arrays of records, no VT_RECORD | `[W32]` `OLEAUT32.Variant` and `SafeArray` lines (the setup has `windows_call_log=all`) | yes |
| | Outlaw Racers `fixtures/outlaw-racers/setup95.plan.json`, 150000 (#3995) | light: Visual Basic 5's 6 `VariantChangeType` calls by 40 s | as above | yes |
| OLEAUT32's number parser for strings: `VariantChangeType` from a BSTR, `Var<type>FromStr` | none found (#3625) | doesn't fit: Outlaw Racers' Visual Basic 5 front end (`D:\SETUP95.EXE`) through to its InstallShield Welcome page makes 6 `VariantChangeType` calls, the first from VT_I4 to VT_I2, none from a BSTR; The Art of Magic's CD setup (InstallShield 6), Next to the copy, about 200 `VariantChangeType` calls, none from a BSTR; Carmageddon II: Sold Out's CD launcher makes one `VariantChangeType` and one `VariantChangeTypeEx` (to VT_BSTR), neither from a BSTR (2ccf21cd6); Montezuma's Return's Visual Basic 5 disc menu, `fixtures/montezumas-return/disc-menu.plan.json` to 40 s, makes 4 `VariantChangeTypeEx` calls to VT_BOOL, and a probe build logs no call of `numparse::parse`, `parse_number` or `r8_from_str`; its 299 OLEAUT32 calls and results are the same on main and the branch; Z's Visual Basic 4 (16-bit) setup from its CD, `SETUP.EXE` to 75 s, makes one OLE2DISP `VariantChangeTypeEx` to VT_I2, and a probe build logs no call of `numparse::parse` (#3940) | a probe build's log line in `variant.rs`'s `parse_number`; `[W32]` `Var<type>FromStr` lines | no |
| The built-in MSXML.DLL's patterns (`src/win32/msxml/pattern.rs`): selectNodes and selectSingleNode | Etherlords, `fixtures/etherlords/vital-mission1.plan.json` (#3940), the only program found that uses the built-in MSXML.DLL (#3926; Etherlords II registers its own MSXML 3) | from power-on to the first Vital mission's map: 996 selectNodes and 825 selectSingleNode calls as it reads its menus, effects, spells and the mission | `[W32]` `MSXML.Node_selectNodes` and `Node_selectSingleNode` lines; a pattern that fails logs `a pattern the built-in DLL can't read` | yes |
| Setups (SETUPX, ADVPACK, InstallShield) | Amok's "Install Direct X" (DirectX 3), Drakan's InstallShield with DirectPlay 6.1a, Sub Culture's DXSETUP (#2157). MechCommander's and Delta Force's US CD setups (#2162) | | `[W32]` SETUPX calls; the setup's end | yes |
| INF AddReg values (`inf.rs`, through SETUPX and ADVPACK) | Amok's "Install Direct X", Reinstall (DirectX 3), `fixtures/amok/dxsetup.plan.json`, 150000 (#3902) | 30 values set through SETUPX | `[INF] Set` lines | yes |
| FindResourceA and FindResourceExA that find nothing (the last error) | Outlaw Racers' CD setup, `fixtures/outlaw-racers/setup.plan.json` (#3902) | 5 calls that return 0 | `[W32]` `FindResource` lines that return 00000000 | yes |
| | Amok's "Install Direct X", `fixtures/amok/dxsetup.plan.json` (#3902) | doesn't fit: its 2 FindResourceA calls find their resource | as above | yes |
| Version resources of the DirectX files the built-in DLLs stand for (`directx_files.rs`: D3DIM, DDRAW16, DDHELP, DSOUND.VXD) | Amok's "Install Direct X", Reinstall (DirectX 3), `fixtures/amok/dxsetup.plan.json`, 150000 (#3535) | DSETUP.DLL reads each system file's version before its reinstall: `DSOUND.VXD`'s `GetFileVersionInfoSizeA` gives 328 bytes on main and the branch, and the pictures and `WININIT.INI` are the same (00cebe31) | `[W32]` `GetFileVersionInfoSizeA` and `GetFileVersionInfoA` from 01732A82 and 01732AA4; the log groups them, so a breakpoint on 01732A82 tells which file each one read | yes |
| | Star Wars: Anakin's Speedway, `fixtures/anakin-speedway/startup.plan.json`, 120000 (#3535) | the game reads `DSOUND.VXD`'s version at startup and stops with a DirectX 7 error at Windows 98 SE's 4.06.03.0518; it starts with the disc's 4.07.00.0700 and with the branch's 4.09.00.0904 (00cebe31) | `[W32]` `GetFileVersionInfoA`; the 30 s picture | yes |
| InstallShield's 16-bit launchers | Wages of War `fixtures/wages-of-war/setup.plan.json`, 100000 (#2445) | the launcher is in the disc's `SETUP` folder; started from the DOS prompt, so it doesn't reach one that a Win32 program, a RunOnce command or a Windows 3.1 program starts | `[W32]` "is InstallShield's setup launcher" | yes |
| | Enemy Infestation `fixtures/enemy-infestation/setup.plan.json`, 100000 (#2445) | another launcher file, in the disc's root folder; also started from the DOS prompt | as above | yes |
| | The Sims' CD menu (`SETUP.EXE` in the disc's root), English, Install (#2820) | a Win32 program starts the launcher, `Setup\English\_s327.exe 1`, and the setup script checks for the `1` | as above, and the setup's Welcome page | no |
| EXE files that DOS loads with the built-in Windows on (`win32::prepare`) | Serpent Isle `fixtures/serpent-isle/start.plan.json`, 14000 (#2445) | EXEC loads three plain DOS EXE files; starts no Windows program and loads no NE file | `EXEC AH=4B` (3), the name of each program | yes |
| PSPs a program makes (INT 21h AH=26h, 55h) and where they end (`Cpu::ends_in_its_maker`) | Bugfixed `fixtures/bugfixed/demo.plan.json`, 25000 (#2834) | the loader makes a PSP with AH=55h for its first program, with an address in its own code at PSP 0Ah; each part's PSP is made under that one with the same address and ends with AH=4Ch back in the loader. Main ends the glenzcube part at the shell at 40 s (32519d46) | `[DOS] Process ... ended: back to` lines; `/api/status` `current_psp` | yes |
| A CD's volume information (`GetVolumeInformationA`) | Where in the U.S.A. is Carmen Sandiego, the disc's menu, `fixtures/where-in-the-usa-is-carmen-sandiego/setup-menu.plan.json`, 100000 (#2589) | 18 calls for the CD's name length and flags, on a disc with Joliet names | `[W32]` `GetVolumeInformationA` | yes |
| ATAPI READ TOC (booted Windows 98 SE) | Windows 98 SE's CD Player, a mixed-mode disc (a data track and two audio tracks) with its subchannel, 300000 (#2705) | CDFS reads the TOC when the disc is mounted, and CD Player times each track from it, the lead-out's address included | the track list and times CD Player shows | no |
| ATAPI read errors and their sense (built-in Windows 98 SE) | Oni `fixtures/oni/training.plan.json`, 200000, from a whole-sector image of its pressed disc (#3146) | its disc check reads one sector mastered to be unreadable through the drive, which fails with a medium error, and goes on to the training level (bc9137741) | `[IDE] CD-ROM read error` lines | yes |
| ATAPI reads of the first track's pregap, LBA -150 to -1 (built-in Windows 98 SE) | Oni `fixtures/oni/training.plan.json`, 200000, from a whole-sector image of its pressed disc (#3163) | doesn't reach it: no read of the pregap, and identical to main at all 23 stops (b469c77ba) | `[IDE] CD-ROM read error` lines that name a negative sector | yes |
| | Black & White `fixtures/black-and-white/prologue.plan.json`, `toadforce`, 150000, from the USA rerelease's bin/cue without the pregap (#3323) | READ CD MSF of LBA -75 to -1, user data only, one sector each, through WNASPI32; it needs them to read (zeros), and faults before 60 s when they fail | `[IDE] CD-ROM read error` lines that name a negative sector, and the ASPI commands of a probe build | yes |
| | The Sims 2 `fixtures/the-sims-2/neighborhood.plan.json`, `software`, 300000, from disc 1's bin/cue without the pregap (#3323) | READ CD MSF of LBA -73 to -3, user data only; it reaches its menus with `-pregap unreadable` and faults before its first window without it (#2925) | as above | yes |
| Free space of a folder drive (GetDiskFreeSpaceA and Ex) | Silent Hill 2's CD setup (InstallShield 6), `fixtures/silent-hill-2/setup-space.plan.json`, C: holding 1.8 GB, 200000 (#3171) | checks "Movies on Hard Disk" (2.2 GB) with GetDiskFreeSpaceExA | the warning or the Select Program Folder page at 35 s; `[W32]` `KERNEL32.GetDiskFreeSpaceExA` | yes |
| | Wages of War `fixtures/wages-of-war/setup.plan.json`, 100000 (#3171) | its InstallShield launcher calls GetDiskFreeSpaceA 10 times on an empty C: | `[W32]` `KERNEL32.GetDiskFreeSpaceA` | yes |
| | The Sims 2 `fixtures/the-sims-2/lot.plan.json`, `software`, 300000 (#3404) | heavy: one GetDiskFreeSpaceExA as the lot loads counts the whole overlay C:, 255 host folders and 2,371 files statted without #3404 | `/api/stats` `free_space` (`folders`, `stats`) | yes |
| | Beetle Crazy Cup `urock-race`, 150000 (#3404) | an overlay C: counted before 20 s: 17 host folders, 66 files statted without #3404 | as above | yes |
| | Stratosphere `fixtures/stratosphere/setup.plan.json`, 150000 (#3404) | InstallShield 5 counts an overlay C: twice, 31 host folders, 36 files statted without #3404 | as above | yes |
| The host-folder cache (`HostDirCache`): misses and `look_again` before a create | Polaris SnoCross `fixtures/polaris-snocross/race.plan.json`, `voodoo3`, 80000 (#4045) | heavy: each race load and quit tries thousands of texture names its folders lack, 16,758 FindFirstFileA calls on one quit; 274,941 stats and 14,318 listings by 90 s on main | `/api/stats` `host_files` (`stats`, `listings`) | yes |
| | Beetle Crazy Cup `urock-race`, `game`, 150000 (#4045) | Win32 file calls and writes into the overlay: 9,810 stats and 172 listings by 150 s on main | as above | yes |
| | Stratosphere `fixtures/stratosphere/setup.plan.json`, `setup` (#4045) | InstallShield 5 makes files and folders in `C:\WINDOWS\TEMP` and checks them, which `look_again` covers: 12,139 stats and 229 listings by 68 s on main | as above | yes |
| DOS file handle device selection | Dark Sun II and Desert Strike `intro.plan.json`, 30000, and Prehistorik 2 `level1-start-det10000.plan.json`, 10000 | S3 setups, INT 21h AH=3Fh in all three and the write helper in Dark Sun II | `fixtures/probe-dos-devices` | yes |
| | Wages of War `fixtures/wages-of-war/setup.plan.json`, `voodoo3`, 100000 | Windows setup calls the same write helper | as above | yes |
| Reads from a CD-ROM drive (`cd_speed`): file reads, program loads, the Win16 DLL search | The Vampire's Coffin `fixtures/the-vampires-coffin/opening.plan.json` (Win16 Director projector, `VAMPIRE\VAMPIRE.EXE` on the disc), 50000 (#3725) | the program the work is for: the opening waits for the drive at `cd_speed=2x` (2.65 s from the logo to the hexagon, 0.85 s at `max`) | `[W16]` `Loaded` lines of its DLLs from D: | yes |
| | CHIP CD-ROM 2's front end `fixtures/chip-cd-rom-2/front-end.plan.json`, `D:\CHIP.EXE`, 50000 (#3725) | a Win16 program that loads its own `AAPLAY.DLL` from the disc's `SYSTEM` folder through the DLL search; frames identical to main at `max` at 10 to 30 s | `[W16] Loaded AAPLAY (D:\SYSTEM\AAPLAY.DLL)` | yes |
| | Star Wars: Jar Jar's Journey `fixtures/jar-jars-journey/setup.plan.json` and `yoda-demo-setup.plan.json`, the disc's `SETUP.EXE` and `DEMO-Y~1.EXE` (InstallShield setups), 50000 (#3725) | Win32 `ReadFile` from the disc: 17 and 10 calls to 30 s; frames identical to main at `max` at 10 to 30 s | `[W32]` `KERNEL32.ReadFile` | yes |
| | Out of This World's DOS demo on CHIP CD-ROM 2, `fixtures/chip-cd-rom-2/out-of-this-world-demo.plan.json`, 50000 (#3725) | DOS file reads (INT 21h) from the disc as its intro loads its `BANK*` files; 34 stops identical to main at `max`, every shot later at `2x` | the `2x` setup's shots against `win`'s | yes |

Doesn't reach:

- WIN.INI and printing: Where in the U.S.A. is Carmen Sandiego?'s
  `setup-menu`, Memphis Math's `install-dialog` and The Magic School
  Bus's start (to 120 s) call no `GetProfileString`, `CreateDC`,
  `CreateIC` or `Escape` (#2586).
- DirectPlay: Bedlam imports DPLAY.DLL but its recorded sessions never
  list providers (#2267).
- Files: no other program renames onto a shown system file (#2184).
- A CD's volume information: Magic and Mayhem's menu and Enemy
  Infestation's setup don't call `GetVolumeInformationA`. No program at
  hand that works on main asks it of a CD without Joliet names (#2589).
- A file's icons (SHELL32's `ExtractIconA`): Adrenix `ADRENIXD.EXE` to
  its menu and Quake's `QLAUNCH.EXE` import it but don't call it. Need
  for Speed: Porsche 2000's disc `AUTORUN.EXE` calls `ExtractIconExA`,
  which main lacks (#3007).

## Candidates to confirm

Programs the data suggests reach an area, without a count from a run
on current main. Confirm with the row's counter before listing one
above.

- Nocturne on `svga_voodoo3` picks Glide at 16 bits (#984), and its
  Voodoo3 run in #2085 left the Direct3D counters at 0. If so, it is a
  heavy built-in GLIDE2X program; no Glide count is recorded.
- Quake 2 through 3dfx's MiniGL (#160), Xenocracy `XENO3DFX.EXE`
  (#196), Riverworld's Glide build `WWORLD.EXE` (#256) and Myth II
  1.8.3's "3Dfx Banshee (Glide)" renderer (#736): built-in GLIDE2X by
  their descriptions, run by hand with no count.
- Adrenix's software driver (85 million `dev` calls), Biosys's lake (79
  million) and Amok (71 million) wrote the Voodoo3's memory from
  translated code on a main of #1278's time. Amok's `level1-win` scene
  makes none by 70 s on main at f4c8e5f1 (its README). The others'
  counts on current main aren't recorded.
- Zanzarah: 12.5 million `dev` calls in a probe run of unknown build.
- American McGee's Alice through OPENGL32 on the Voodoo3: 3.2 to 4.2
  million triangles in level 1; no plan yet.
- Phoenix through OPENGL32 on the Voodoo3: 75,764 draws with a second
  texture stage; no plan yet.
- Quake III and Serious Sam on the ToadForce: the only DESTCOLOR/ONE,
  DESTCOLOR/SRCALPHA and INVSRCALPHA/ONE blends, from traces of work
  runs with no fixture folder.
- Evil Islands needs `cpu=pentium_mmx` or later, so it likely runs MMX
  code; not counted.
- Lands of Lore 2 (DOS, `GLIDE2X.OVL`): about 500,000 triangles on a
  Voodoo2 since #2115; no plan yet.

## Where scenes are thin

Areas with one or two programs, where a new scene adds most: PowerVR
(Tomb Raider's two builds, no fixture folder); Voodoo texture setup
(Leadfoot's Glide race alone); the Voodoo2 2D blitter (Prince of Persia
3D); the Banshee and Voodoo3 2D engine (Glover and Moto Racer on booted
images); 32-bit Voodoo3 scanout; MMX (Nocturne; Delta Force has no plan
yet), with no 3DNow! program; ACM (Demolition Racer); Video 1 (Biosys);
clipped blits (Stratosphere); a windowed primary's palette (Bedlam);
COMCTL32 property sheets (Outlaw Racers); TLS (Rage Rally, Demolition
Racer).

Heavy programs with no plan yet: Soldier of Fortune, Unreal Gold.
Soldier of Fortune II's plan plays its opening cut scenes and doesn't
reach the helicopter ride.

## Tiers

The tiers are AGENTS.md's. For each, the rows above that a change in
that tier usually touches.

- **Tier 1** (two to four other programs): "CPU, timing and memory" (all of
  it), "Display cards" and "ToadForce" (a card's setup, its common draw
  path, its renderer), the Sound Blaster, OPL and GUS rows (the game suite
  covers them), and "DOS and Win32 file calls". Runs are deterministic where
  the row's Det. column allows: a change to a card's OpenGL renderer is
  compared with `renderer=opengl`. A change to `cycles=auto` or `max` takes
  the form for runs that can't be deterministic, as a heavy run. "What each
  kind of change shows" in [comparing-builds.md](comparing-builds.md) says
  which programs to time, and when.
- **Tier 2** (one other program that reaches the path): "DirectDraw and
  Direct3D", "GDI and USER (Win32)", "Win16", the Win32 and 16-bit
  rows of "Sound" and "Video playback", and DirectInput, DirectPlay,
  the registry and COM. The "Doesn't reach" lists record the searches
  that found no program, which saves the next agent the same search;
  still check the counter on the program you pick.
- **Tier 3** (no other program): a row is only relevant here when part
  of the change also touches a path working programs take; that part
  is in tier 1 or 2, whichever covers the path, and picks from the row
  as above.

## Fixture scenes

The settings of the scenes named above. The game's own setup is what
the fixture README describes; "built-in 98 SE" is `builtin_windows=true`,
`windows_version=98se`. Runs start at the plan's start time.

| Game | Release and install | Machine | Scene | Cycles, start time |
|---|---|---|---|---|
| Actua Soccer 2 (1997) | Packard Bell Dutch CD, installed with its setup | built-in 98 SE, ToadForce in software, `pentium_ii`, 128 MB | `d3d3-practice.plan.json`: Sound/Video's D3D 3 at 640x400, a practice match from 115 s | 150000, 1998-09-01 12:00:00 |
| Adrenix (1998) | CD, `ADRENIXD.EXE` (the Direct3D build) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB | the menu to mission 1 on Veteran; no plan yet | 150000 |
| Age of Empires II: The Conquerors (2000) | The Age of Kings and The Conquerors CDs, installed with their setups | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB (`fixtures/age-of-empires-2/voodoo3.conf`) | `fixtures/age-of-empires-2/aoc-menu.plan.json`: the menus at 800x600, a recorded game played back from 110 s | 150000, 2000-09-01 12:00:00 |
| Alien Logic (1995) | CD 1.00, installed with its INSTALL.EXE (Deluxe) | DOS, `svga.conf` (`svga`, 486, 16 MB, SB16 and GUS, as `--no-config` gives), C: under an overlay | `intro.plan.json`: the title, the menu, Start new game at 17 s, the opening film to 95 s | 150000, 1995-06-01 12:00:00 |
| Aliens: A Comic Book Adventure (1995) | CD, installed with the first disc's INSTALL.BAT, SB16 in SETUP | DOS, the default machine, C: under an overlay | `second-run.plan.json`: the menu, QUIT, the game again, LOAD ADVENTURE at 98 s | 100000, 1995-04-11 12:34:56 |
| Amok (1996) | CD; C: holds the `DIG.INI` of the disc's sound setup (Sound Blaster 16) | DOS, `svga`, `cpu=pentium`, 16 MB, SB16 (`dos.conf`); built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB (`voodoo3.conf`) | `level1-dos.plan.json`, `level1-win.plan.json`: the intro, a new game, a stretch of level 1; `dxsetup.plan.json`: the menu's DirectX 3 setup to its restart prompt | 150000, 1996-12-01 12:00:00 |
| Beetle Crazy Cup (2000) | CD, installed with its SETUP.EXE, VideoSetup 640x480x16 | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, C: under an overlay | `urock-race.plan.json`: Escape through the intro, Game, Quick Race, the race at U-Rock from 84 s, shots to 90 s | 150000, 2000-06-01 12:00:00 |
| Bilingual Adventure (1979) | the SAM76 release, unpacked as it comes (no install) | DOS, `svga.conf` (`svga`, 486, 16 MB), C: under an overlay | `title.plan.json`: the CGA title, `e` for English, width 80, `onwards`, the first room | 20000, 1992-09-08 12:00:00 |
| Black & White (2001) | installed | built-in 98 SE, ToadForce, `pentium_ii`, 256 MB (`fixtures/black-and-white/toadforce.conf`) | `fixtures/black-and-white/prologue.plan.json`: Escape through the intro, name `abc` at 90 s, the in-engine prologue from 150 s | 150000, 1999-06-01 12:00:00 |
| Biosys (1999) | installed | built-in 98 SE, `svga_voodoo3` | the menu, the stream, no plan yet; the game in play, `game.plan.json` (committed) | 100000 to 200000 |
| Carmageddon II: Carpocalypse Now (1998) | European Sold Out Software CD, installed with the disc's SETUP.EXE (QuickTime 3.0.2, no DirectX 6) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, C: under an overlay (`fixtures/carmageddon-2/voodoo3.conf`) | `fixtures/carmageddon-2/nice-beaver.plan.json`: the launcher's 3DFX (Glide), the intro skipped, Nice Beaver, the race from 56 s | 150000, 1998-10-19 12:00:00 |
| Chaos Overlords (1996) | 1.1, GOG, unwrapped | Voodoo3 | the title, the map on turn 1; no plan yet | 200000 |
| Civilization II (1996) | CD, installed with its setup (Video for Windows 1.1e too) | built-in 98 SE, `svga`, `pentium`, 32 MB (`fixtures/civilization-2/game.conf`) | `fixtures/civilization-2/civilopedia.plan.json`: the intro film, a new game, the Civilopedia's Archers, the dialog that names a city | 150000, 1996-06-01 12:00:00 |
| CyberStorm 2 (1998) | installed | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB | the preferences, the start of mission 1; no plan yet | |
| Demolition Racer (1999) | European CD, `installed-wma` (WMA runtime copied in, 800x600, fog, one player) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB (`fixtures/demolition-racer/voodoo3.conf`) | `fixtures/demolition-racer/race-a68d9c59.plan.json` (the race from 135 s) | 60000, 1999-11-01 12:00:00 |
| Earthworm Jim 3D (2000) | GOG, unwrapped | built-in 98 SE, `svga_voodoo3` or ToadForce, `pentium_ii`, 128 MB (`fixtures/earthworm-jim-3d/voodoo3.conf`) | `fixtures/earthworm-jim-3d/dialogue.plan.json`: waits for the main menu, the opening, Pick a Game and Jim's brain, then Peter Puppy's first line from `dialogue`+30 s to +120 s | 150000, 2000-11-01 12:00:00 |
| Enemy Infestation (1998) | CD | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB (`enemy-infestation-game.conf`) | the intro to the prologue after the cocoons, with the IPX and TCP/IP lobbies, and the two-instance game; no plan yet | `cycles=auto` |
| Enemy Infestation (1998) | CD, installed | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB (`voodoo3-game.conf`) | `prologue-credits.plan.json`: Escape twice through the intro, the prologue from 80 s with a fight, quit to the menu at 100 s, the credits from 112 s | 150000, 1999-06-01 12:00:00 |
| Evil Islands (2000) | GOG 1.06, unwrapped | built-in 98 SE, ToadForce OpenGL, `pentium_iii`, 256 MB | the first island; no plan yet | 100000, 1995-04-11 12:34:56 |
| F1 Championship Season 2000 (2000) | EA SPORTS English CD, 1.0, installed with its setup | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, C: under an overlay (`fixtures/f1-championship-season-2000/voodoo3.conf`) | `fixtures/f1-championship-season-2000/quick-race.plan.json`: F1Config's OK, the films, Quick Race at Albert Park, the start from pole, the accelerator held from `race`+14 s, to `race`+36 s | 150000, 2000-11-08 12:00:00 |
| Formula 1 (1997) | USA CD, version unknown, installed with its SETUP (defaults, English) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay (`fixtures/formula-1/voodoo3.conf`) | `fixtures/formula-1/title-menu.plan.json`: the intro film through DirectShow, Esc at 40 s, the title screen, Enter at 50 s, the game select menu, the demo loading at 85 s | 150000, 1997-12-01 12:00:00 |
| Fur Fighters (2000) | CD, 1.2 (the CD holds Acclaim's last patch), installed with its setup | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, C: under an overlay (`fixtures/fur-fighters/voodoo3.conf`) | `fixtures/fur-fighters/level-start.plan.json`: the Change device box, the title, a new game in the first slot, Roofus at Select Character at `game`+69 s, the first level's load and cutscene, Esc at +125 s, the level from +160 s to +200 s | 200000, 2000-11-01 12:00:00 |
| Spearhead (1998) | European CD (English), `Spearhead.exe` of 1998-07-29, installed with its SETUP (3dfx, Normal) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay (`fixtures/spearhead/voodoo3.conf`) | `fixtures/spearhead/mission-editor.plan.json`: the mission editor from power-on, no input, stops at 10 and 20 s | 150000, 1998-09-01 12:00:00 |
| G-Police (1997) | CD, v1.18, installed with its SETUP (default folder, DirectX 5 declined) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay (`voodoo3.conf`) | `mission1.plan.json`: the launcher's Play G-Police at 30 s, the films skipped, New Mission, the briefing, mission 1 hovering before the hangar from 110 s to 150 s | 200000, 1998-01-01 12:00:00 |
| Glover (1998) | CD, installed | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay (`fixtures/glover/voodoo3.conf`) | `fixtures/glover/title.plan.json`: the opening film, the title and the menus up to the save slots | 150000, 1998-11-01 12:00:00 |
| The Gungan Frontier (1999) | Windows v1.0 CD, Typical install and QuickTime 3.0.2 | built-in 98 SE, `svga_s3`, `pentium_iii`, 128 MB, C: under an overlay (`fixtures/the-gungan-frontier/s3.conf`) | `fixtures/the-gungan-frontier/training-opening.plan.json`: the title, Training Mission from the menu at 31 s, the crawl and the film to 140 s | 150000, 1999-06-01 12:00:00 |
| Invention Studio | English CD, empty C: under an overlay | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB | `fixtures/invention-studio/setup.plan.json` reaches Quick Install through completion at 18.5 s | 80000, 1999-06-01 12:00:00 |
| Inventor Labs | English CD, empty C: under an overlay | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB | `fixtures/inventor-labs/setup.plan.json` reaches Win16 installer through the start of extraction at 11 s | 80000, 1999-06-01 12:00:00 |
| Inventor Labs (1996) | CD, empty C: | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, 800x600x16 | `fixtures/inventor-labs/dirdib/launcher.plan.json` runs the CD launcher to the license prompt at 5 s with #4260 | 50000, 1998-06-25 12:00:00 |
| Inventor Labs – Transportation (1997) | CD, default install with QuickTime 2.12 and Setup Later | built-in 98 SE, Voodoo3, `pentium_ii`, 64 MB, 800×600×16 | `signpost.plan.json` follows Enter Labs to the machine shop, Controls and the signpost | 100000, 1998-06-25 12:00:00 |
| Jane's Attack Squadron (2002) | USA retail CD, 1.00B, default installation | built-in 98 SE, ToadForce OpenGL, `pentium_iii`, 256 MB, `windows_color_depth=32` (`fixtures/attack-squadron/toadforce-gl.conf`) | `fixtures/attack-squadron/takeoff.plan.json`: B-24D Takeoff Lesson, cockpit and chase views | 100000, 2002-03-26 12:00:00 |
| Jane's Longbow 2 | Stock 2.07F CDs, Casual and Express install, with no separate DirectX runtime | built-in 98 SE, Voodoo3 software, `pentium_ii`, 128 MB (`fixtures/longbow-2/builtin.conf`) | `fixtures/longbow-2/instant-action.plan.json`: base to Instant Action, cockpit at 55 s, chase at 65 and 75 s. Requires #4298 | 100000, 1998-06-01 12:00:00 |
| Jane's F-15 (1998) | Stock retail 1.02F CD, Casual and Express install, with no separate DirectX runtime | built-in 98 SE, Voodoo3 software, `pentium_ii`, 128 MB (`fixtures/janes-f15-flight/builtin.conf`) | `fixtures/janes-f15-flight/takeoff.plan.json`: Basic Flight Takeoff, with named waits for the menus, briefing and both cockpit views | 100000, 1998-06-01 12:00:00 |
| Jane's WWII Fighters (1998) | OEM 1.03F, Full installation from Disc 1, Disc 2's original image in D: | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, 128 MB, `windows_color_depth=16`, C: under an overlay (`fixtures/janes-wwii-fighters/voodoo3.conf`) | `fixtures/janes-wwii-fighters/fly-now.plan.json`: cockpit, chase, bank and map | 100000, 2000-01-03 12:00:00 |
| Knights of Xentar (1994) | CD, installed with its INSTALL (Sound Blaster Pro, Wide Screen) | DOS, the default machine, real mode, C: under an overlay (`fixtures/knights-of-xentar/dos.conf`) | `fixtures/knights-of-xentar/title-newgame.plan.json`: intro, title menu (waited for), new game, the first town scene | 20000, 1994-12-01 12:00:00 |
| Leadfoot (2001) | CD, setup Full | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB (`fixtures/leadfoot/voodoo3.conf`) | `fixtures/leadfoot/d3d-race.plan.json` (the Direct3D driver, to 156.65 s in the race), `fixtures/leadfoot/glide-race.plan.json` (the Glide driver, to the race at 168.65 s); both for builds that play the Indeo 5 intro | 150000, 2001-06-01 12:00:00 |
| LEGO Island (1997) | English CD, default install | built-in 98 SE, Voodoo3 in software, `pentium_ii`, 128 MB | `startup.plan.json`: the launcher and the game's Direct3DRM initialization | 150000, 1999-06-01 12:00:00 |
| LEGOLAND (2000) | English CD V.0.229, Typical install | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, 128 MB, C: under an overlay | `fixtures/legoland/startup.plan.json`: opening logo, then a wait for Player Details after the narrated introduction | 100000, 2000-04-15 12:00:00 |
| Luftwaffe Commander (1998) | US CD 1.0, installed with its setup (Typical, DirectX and DirectX Media) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB (`fixtures/luftwaffe-commander/voodoo3.conf`), C: under an overlay | `fixtures/luftwaffe-commander/flynow.plan.json`: the film clicked away, waits for the menu and the loaded mission, the flight from 20 s with the outside view and the map, to 62.9 s | 50000, 1998-12-05 12:00:00 |
| M1 Tank Platoon II (1998) | US CD, installed with its setup (Typical, no DirectX or DirectPlay) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay (`fixtures/m1-tank-platoon-2/voodoo3.conf`) | `fixtures/m1-tank-platoon-2/glide-battle.plan.json`: the intro, Configuration set to Glide, a new platoon, the single battle Entrenched to 228 s in the commander's station and the chase view | 150000, 1998-03-01 12:00:00 |
| Magic and Mayhem (1998) | CD, installed with its setup, 1.100 with the publisher's 1.1 patch (`installed/`); the disc alone (`menu.plan.json`) | built-in 98 SE, `svga_s3`, `pentium_ii`, 64 MB (`installed/s3.conf`), C: under an overlay; `voodoo3.conf` for the disc's menu | `installed/battle.plan.json`: the menus into a Quick Battle, the map scrolled from 47.7 s; `installed/music-volume.plan.json`: Preferences, the Music slider to each end; `menu.plan.json`: the disc's menu | 150000, 1998-11-01 12:00:00 (the disc's menu: 100000, 1999-06-01 12:00:00) |
| Magic: The Gathering - BattleMage (1997) | US CD, installed with its setup | built-in 98 SE, `svga_toadforce`, `pentium_ii`, 64 MB, C: under an overlay | `intro.plan.json`: the logo and the opening films with no input, the main menu at 175 s; `campaign.plan.json`: Campaign clicked at 176 s, its film, a wizard picked at 301 s, clicks with `click_settle_ms` 50 | 150000, 1997-12-01 12:00:00 |
| Mario Teaches Typing 2 | MARIO2 CD 2.0, installed by the plan | built-in 98 SE, 640x480 at 8 bits, `svga_voodoo3`, `pentium_ii`, 64 MB | `launcher.plan.json`: install, launch, skip the intro, quit from the student menu to DOS. Needs #4267 | 150000, 1996-06-01 12:00:00 |
| Max Payne (2001) | installed, the disc's no-CD `MaxPayne.exe` | ToadForce, OpenGL (`pr2066-toadforce.conf`) | `intro-menu.plan.json`: launcher Play at 5 s, the in-engine intro, the 3D menu | 150000, 1999-06-01 12:00:00 |
| MechCommander Gold (1999) | Europe CD (`NOUVEAU`), installed with its setup (all components) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, `windows_resolution=800x600`, C: under an overlay (`fixtures/mechcommander-gold/voodoo3.conf`) | `fixtures/mechcommander-gold/mission-editor-terrains.plan.json`: `MCEditor.exe` through `wait_frame` stops to a new mission map and **Map Features -> Terrains** at `new-mission-dialog+12000` | 150000, 1999-06-01 12:00:00 |
| MechCommander 2 (2001) | USA CD, Full Install (`Mc2Rel.exe` 00,1,6,2522), post-config `options.cfg` | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, `windows_resolution=800x600`, C: under an overlay (`fixtures/mechcommander-2/voodoo3.conf`) | `fixtures/mechcommander-2/main-menu.plan.json`: SafeDisc 2 unpack, `GameOS.vxd`, `DPNET.Lobbied_Initialize`, intro FMV skipped via Escape, `wait_frame` for main menu, click OPTIONS (`main-menu+5000`) | 150000, 2001-07-01 12:00:00 |
| MechWarrior 3 (1999) | USA CD, version 1.00, installed with its setup | built-in 98 SE, `svga_voodoo3` or `svga_toadforce`, `pentium_ii`, 128 MB, 800x600 (`fixtures/mechwarrior-3/`), `renderer` `software` or `opengl` | `big-lake-voodoo3.plan.json` and `big-lake-toadforce.plan.json`: a new pilot, Instant Action's Big Lake battle, four against four, until 131.7 s | 150000, 1999-06-01 12:00:00 |
| MechWarrior 4: Mercenaries (2002) | USA 2CD (`MW4Mercs.exe` 50.6.9.3002), installed with Express Install | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, 128 MB (`fixtures/mechwarrior-4-mercenaries/voodoo3.conf`) | `instant-action.plan.json`: Config Utility, EULA, intro skip, pilot creation, Main Menu, Instant Action (`Eaton - Merc Alley`, Day) into cockpit, movement and firing to `ia`+42 s (4.54M triangles, 4,065 flips) | 200000, 2002-11-01 12:00:00 |
| MechWarrior 4: Vengeance (2000) | USA 2CD retail, `mw4.exe` `01.06.11.0220`, installed with `SETUP.EXE` under built-in 98 SE (all 4 TTFs registered in `REGISTRY.REG`) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB, `windows_resolution=800x600`, C: under an overlay (`fixtures/mechwarrior-4-vengeance/voodoo3.conf`) | `fixtures/mechwarrior-4-vengeance/roster.plan.json`: `MW4.EXE` through `wait_frame` stops (`config-util`, `eula`), intro FMV skipped with Escape, **CREATE PILOT PROFILE** cancelled to the **Roster** screen at `eula+18000` | 150000, 2000-11-22 12:00:00 |
| | the same | the same, with `renderer` `software` or `opengl`, on `svga_voodoo3` or `svga_toadforce` | `fight-voodoo3.plan.json` and `fight-toadforce.plan.json`: a new pilot, Instant Action's first mission in an Argus, to its enemies and a fight until 158 s | 150000, 2000-11-22 12:00:00 |
| MDK2 (2000) | installed | built-in 98 SE, ToadForce, `pentium_ii`, 256 MB (`fixtures/mdk2/toadforce.conf`) | `fixtures/mdk2/demo.plan.json`: launcher, Enter twice, Escape through the intro, the 3D demo from 127.5 s | 100000, 1999-06-01 12:00:00 |
| Men in Black: The Game (1997) | CD, installed with its SETUP.EXE (Maximum) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay | `hallway.plan.json`: New Game at 34 s, the New York hallway from 85 s, the inventory, a shot | 30000, 1999-06-01 12:00:00 |
| Memphis Math (1994) | CD | built-in 98 SE, `windows_color_depth=8` (`fixtures/memphis-math/game.conf`, `svga.conf`) | `fixtures/memphis-math/login-objective.plan.json`, `opening-story.plan.json`, `install-dialog.plan.json`, `install-vfw.plan.json` (the whole install, Video for Windows 1.1 included); the local `play-and-exit.steps.json` | 20000 to 100000, 1995-04-11 12:34:56 |
| Metal Marines (1995) | CD, Win16 | built-in 98 SE, S3, `windows_color_depth=8`, `cpu=pentium` | the title; no plan yet | 30000 to 100000 |
| Microsoft Dinosaurs (Japanese) | CD, setup dated January 1995; no install, setup runs from the CD | built-in 98 SE, `windows_locale=ja-JP`, `svga_s3`, `pentium_ii`, 64 MB (`fixtures/microsoft-dinosaurs-jp/win98se.conf`) | `setup-mnemonics.plan.json`: setup's welcome dialog, X pressed for its 1Eh/1Fh mnemonic, the quit dialog | 100000, 1996-06-01 12:00:00 |
| Montezuma's Return (1997) | Sold Out Software CD (1.29W), installed with its SETUP.EXE (Huge) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB (`fixtures/montezumas-return/voodoo3.conf`) | `glide-menus.plan.json`: WMENU, the 3Dfx version's title, name entry, level pyramid and the Temple to 90 s; `disc-menu.plan.json`: the CD's Visual Basic 5 menu to 40 s | 150000, 1997-12-01 12:00:00 |
| Myth: The Fallen Lords (1997) | CD, 1.3 with Project Magma 1.5 (`installed-patched-1.5`) | built-in 98 SE, ToadForce OpenGL, `pentium_ii`, 128 MB (`toadforce.conf`) | `crows-bridge.plan.json`: the intro, New Game, the briefing and film, Crow's Bridge to 150 s after the campaign map | 112500, 1995-04-11 12:34:56 |
| Myth II (1998) | 1.3 with Project Magma 1.8.5 | built-in 98 SE, ToadForce, `pentium_ii`, 128 MB (`fixtures/myth-2/toadforce.conf`) | `fixtures/myth-2/willow-creek-play.plan.json`: Willow Creek on Normal, 15 s into the mission | 112500, 1995-04-11 12:34:56 |
| Myth III (2001) | 1.3.1 | built-in 98 SE, ToadForce, `pentium_ii`, 128 MB (`fixtures/myth-3/toadforce.conf`) | `fixtures/myth-3/yursgrad-play.plan.json`: Defense of Yursgrad, 40 s into the mission; `yursgrad-battle-450k.plan.json`: the same mission to the first wave's fight at 245 to 275 s | 112500 and 450000, 1995-04-11 12:34:56 |
| NBA Live 2000 (1999) | English CD, `NBAWIN.EXE` 1.0.0.4, Typical install | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB (`fixtures/nba-live-2000/voodoo3.conf`) | `fixtures/nba-live-2000/opening.plan.json`: opening movie and Knicks vs. Spurs, through the first possession | 250000, 2000-01-03 12:00:00 |
| NHL 2000 (1999) | USA alternate rerelease CUE/BIN, Typical install | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB (`fixtures/nhl-2000/voodoo3.conf`) | `fixtures/nhl-2000/opening.plan.json`: opening and Buffalo at Dallas exhibition into early play | 100000, 2000-01-03 12:00:00 |
| Nocturne (1999) | installed | built-in 98 SE, ToadForce, `pentium_ii`, 256 MB (`fixtures/nocturne/toadforce.conf`) | `fixtures/nocturne/volume1-hq.plan.json`: Escape at 35 s, Start, Volume 1, the HQ in 3D from 105 s; `opening.plan.json` (from 1999-11-01): the opening film with no input | 150000, 1999-06-01 12:00:00 |
| Oni (2001) | installed | built-in 98 SE, ToadForce OpenGL, `pentium_ii`, 256 MB (`oni-oni.conf`) | the training, the fight in the warehouse; no plan yet | `cycles=max` |
| Outlaw Racers (1998) | Sold Out Software CD of 1999, `SOLDSET.EXE`; each plan sets Hardware Acceleration in `ORCONFIG.EXE` first | built-in 98 SE, Voodoo3, `pentium_ii`, 128 MB (`fixtures/outlaw-racers/voodoo3.conf`) | `fixtures/outlaw-racers/intro-film.plan.json`, `menu-race.plan.json`, `rain-race.plan.json` | 150000, 1999-06-01 12:00:00 |
| Panzer Commander (1998) | CD, version 1.0, installed with its SETUP | built-in 98 SE, `svga_voodoo3` or `svga_toadforce`, `pentium_ii`, 128 MB, C: under an overlay (`fixtures/panzer-commander/voodoo3.conf`) | `fixtures/panzer-commander/training.plan.json` and `turn.plan.json`: Escape past the films, the first single mission, driving, turning, firing and eight views | 150000, 1998-12-01 12:00:00 |
| Pit Droids (1999) | English CD 1.0, Typical install with bundled QuickTime 4.0.2 Full | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, 64 MB, C: under an overlay (`fixtures/pit-droids/voodoo3.conf`) | `fixtures/pit-droids/intro.plan.json`: logo, crawl and film to 95 s | 120000, 1999-08-20 12:00:00 |
| Prehistorik (1991) | GOG, its `data` folder as a CD-ROM drive | DOS, `svga_s3`, 16 MB, SB16 (`fixtures/prehistorik/s3.conf`) | `fixtures/prehistorik/level1-start-det10000.plan.json`: the title screens and level 1's first screens | 10000, 1995-04-11 12:34:56 |
| Prehistorik 2 (1993) | GOG, its `data` folder as a CD-ROM drive | DOS, `svga_s3`, 16 MB, SB16 (`fixtures/prehistorik-2/s3.conf`) | `fixtures/prehistorik-2/level1-start-det10000.plan.json`, whose stop at 2.9 s, before the title music's first block, is the one #1732's check used | 10000, 1995-04-11 12:34:56 |
| Project IGI (2000) | Europe rerelease CD, its own setup, 640x480x16 in the installed copy | built-in 98 SE, `pentium_ii`, 128 MB; `fixtures/project-igi/voodoo3.conf` (`svga_voodoo3`) and `toadforce.conf` | `fixtures/project-igi/m1-play-800.plan.json` (Voodoo3: 800x600x16, Trainyard), `m1-play-tf.plan.json` (ToadForce 640x480) | 150000, 2000-12-01 12:00:00 |
| Quake (1996) | GOG, 1.08 | DOS, `cpu=pentium`, 32 MB, SB16 (`quake-sw.conf`) | the start of E1M1, E2M1 at 800x600, E4M1 at 1024x768; no plan yet | 60000 or 150000 |
| Quake: GLQuake (1997) | the Quake folder's install | built-in 98 SE, `svga_s3` with a 12 MB Voodoo2, `pentium_ii`, `windows_color_depth=16`; `quake-gl.conf` (the built-in OPENGL32), `quake-gl-minigl.conf` (3dfx's MiniGL over the built-in GLIDE2X) | the attract demo from power-on; the start of E1M1 and E3M2, no plan yet | 150000 |
| Rage Rally (2000) | 2002 Lithuanian CD, laid out from the MSI's tables, `RAGERALY.REG` | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB | `goldstone-race.plan.json`: Time Trial, Goldstone, 10 s holding Up, shots to 70 s | 150000, 2000-06-01 12:00:00 |
| Rage of Mages (1998) | unwrapped | built-in 98 SE, `svga_voodoo3`, `pentium_ii` | the river in mission 1; no plan yet | 450000 |
| Redguard (1998) | USA discs, the 3Dfx version (`RGFX.EXE`) | built-in 98 SE, `voodoo=true`, `cpu=pentium`, 32 MB | `ship-fight.plan.json`, `harbour.plan.json` | 300000 |
| Shipwreckers! (1997) | CD, installed with its SETUP (Typical) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay | `harbour.plan.json`: Escape through the films, 1 Player, Start Game, level 1's harbour from `menu`+8 s, sailing to `menu`+30 s | 150000, 1997-12-01 12:00:00 |
| Silent Hill 2 (2002) | US CD 1 of 3, setup only | built-in 98 SE, ToadForce in software, `pentium_ii`, 128 MB, C: a copy of a folder holding 1.8 GB | `setup-space.plan.json`: the setup to "Movies on Hard Disk" and Next at 28 s | 200000, 2002-12-01 12:00:00 |
| Silent Hunter II (2001) | US CD, 1.00.06, Maximum Install with QuickTime 5, DirectX declined; its first run's hardware dialog left as it was, then Configuration, Graphics, 800x600x32 | built-in 98 SE, ToadForce in software and in OpenGL, `pentium_iii`, 256 MB, C: under an overlay | `sea.plan.json`: Escape through the film, Single Mission, Training 3, the binoculars at 180 s, the bridge at 195 s and the results screen at 205 s | 150000, 2001-11-01 12:00:00 |
| Skipper & Skito: 1,2,3 (2001) | German CD, installed with its `LAUNCHER.EXE` (Normal, DirectX 6.1 ticked) | built-in 98 SE at 800x600x16, `svga_voodoo3`, `pentium_ii`, 64 MB, `[printer] output=pdf`, C: under an overlay (`fixtures/skipper-and-skito-123/win98.conf`) | `print.plan.json`: a new player, a worksheet printed at 93 s, a 123-klopädie page at 123 s, the screensaver from 152 s; `klopaedie.plan.json`: the 123-klopädie page alone | 150000, 2001-12-01 12:00:00 |
| Soldier of Fortune (2000) | Platinum 1.07f, GOG, unwrapped; `c-extra\` copied over (registry, 800x600 config) | built-in 98 SE, `pentium_ii`, 128 MB; `sof-tf.conf` (ToadForce OpenGL), `sof-v3.conf` (Voodoo3, `voodoo_renderer=opengl`) | the station, by an enemy and by a body, the New York cut scene; no plan yet | `cycles=auto` |
| Soldier of Fortune II (2002) | Gold 1.03, GOG, unwrapped | built-in 98 SE, ToadForce OpenGL, `pentium_ii`, 256 MB (`fixtures/soldier-of-fortune-2/toadforce.conf`; the local `sof2-play-max.conf` adds `cycles=max`) | `fixtures/soldier-of-fortune-2/opening-cutscenes.plan.json` (to 420 s); the start of Colombia 1's helicopter ride, Prague 2's alley and the start of Prague 1's cut scene, no plan yet | 150000 for the plan, `cycles=max` for the others |
| Star Wars: Anakin's Speedway (1999) | Original CD, 1.0, Typical install, with the disc's original DirectX 7 `DSOUND.VXD` | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, 64 MB, C: under an overlay | `fixtures/anakin-speedway/driving/driving.plan.json`: the intro, Tatooine, driving at speed 3 and clicking the fuel gauge | 120000, 1999-12-13 12:00:00 |
| Star Wars: X-Wing Alliance (1999) | English CD, 1.0, Complete installation, default pilot | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, 128 MB, C: under an overlay | `fixtures/x-wing-alliance/cargo-approach.plan.json`: Aeron's Lesson, 640x480 hardware cockpit, targeting cargo from 85 to 115 s | 150000, 1999-03-01 12:00:00 |
| Stratosphere (1998) | CD, installed with its setup (Maximum Install) | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 64 MB, C: under an overlay | `flying.plan.json`: Escape through the films, 3D Driver set to Primary 3D, Single Mission, The Crow Flies, build mode by `menu`+66.6 s, flying in it from +70 to +95 s | 150000, 1998-06-01 12:00:00 |
| Test Drive 4 (1997) | `TD4_3DFX.EXE`, installed on the built-in Windows (`installed\builtin`) | built-in 98 SE, `pentium_ii`, 64 MB; Voodoo2 (`svga_s3`, `voodoo=true`, `voodoo_model=voodoo2`, 12 MB) or `svga_voodoo3` | `race.plan.json`: the menus, then 15 s of a race on a Voodoo3; no plan yet for a Voodoo2 | 150000, 1999-06-01 12:00:00 |
| Terminator: SkyNET (1996) | DOS | 32 MB, AWE32; VESA 640x480 | a start at 640x480; no plan yet | 150000 |
| The Ultimate Doom (1995) | GOG | DOS, `ultdoom-game*.conf` for each sound card | the start of E1M1, the title on an SB16, E1M1 on a GUS; no plan yet | 60000 |
| Timon & Pumbaa's Jungle Games (1995) | CD, installed with its SETUP.EXE (Full, Quick) | built-in 98 SE, `windows_color_depth=8`, `pentium_ii`, C: under an overlay | `pinball.plan.json`: Escape through the opening, the map, Jungle Pinball, a ball launched and flipped to 108 s | 60000, 1995-11-06 12:00:00 |
| Tonka Construction 2 (1999) | Hasbro Interactive CD, default install, no profiles | built-in 98 SE, `svga_voodoo3`, `pentium_ii`, 128 MB | `desert.plan.json` signs in and opens the first Desert mission | 150000, 1999-10-01 12:00:00 |
| Tribal Rage (1998) | installed | built-in 98 SE, ToadForce, `pentium_ii`, 128 MB | the campaign's zone; no plan yet | 112500 |
| Ultima VII: The Black Gate (1992) | GOG | DOS, 16 MB, `ems=false`, SB16 and GUS (`u7-profile-u7.conf`) | Trinsic; no plan yet | 14000 |
| Ultima VII Part Two (1993) | GOG, unwrapped | DOS, mode 13h (`fixtures/serpent-isle/dos.conf`) | the local `si.plan.json`; `fixtures/serpent-isle/walk.plan.json`: a new game and a walk on the shore | 14000, 1995-04-11 12:34:56 |
| Ultima VIII: Pagan (1994) | GOG, unwrapped | DOS, SVGA, 16 MB, EMS, SB Pro | `second-run.plan.json`: a new game, quit, the game again, the quit dialog's yes clicked at 254 s | 100000, 1995-04-11 12:34:56 |
| The Monuments of Mars (1991) | the four shareware volumes, unpacked as they come (no install) | DOS, `mars1.conf` to `mars4.conf` (`svga`, 486, 16 MB), C: under an overlay | `title-level.plan.json`: the title, Space, the menu, J, level 1 with the status bar | 3000, 1991-06-01 12:00:00 |
| Ultimate Domain (1994) | CD, installed with the disc's INSTALL.BAT | DOS, the default machine, C: under an overlay | `new-game.plan.json`: the intro, the title, a new game with the default name, the map from 165 s, the island through a few seasons | 50000, 1994-10-01 12:00:00 |
| UltraFighters (1998) | i-Magic CD, installed with its SETUP.EXE and the DirectX Media runtime it offers; the image's `Dragon.mdl` and `F86.mdl` are damaged | built-in 98 SE, `svga_voodoo3` in software, `pentium_ii`, C: under an overlay (`fixtures/ultrafighters/game.conf`) | `fixtures/ultrafighters/training-flight.plan.json`: the intro film, a wait for the main menu's picture (115.7 s), a pilot, the Air-Air training with group B set to the Wolfbat at menu+28 s, the launch tube at +34 s, the flight from +37 s | 150000, 1998-12-01 12:00:00 |
| War of the Worlds (1998) | installed | built-in 98 SE, ToadForce, `pentium_ii`, 128 MB | from power-on: intro film, Escape at 50 s | 150000 |
| Warhammer: Dark Omen (1998) | English CD, installed with its setup | built-in 98 SE, ToadForce in software, `pentium_ii`, 128 MB | `cpu-tutorial.plan.json`: CPU in Options, the tutorial's battle from 54 s | 150000, 1998-09-01 12:00:00 |
| Wizardry 7 Gold (1996) | GOG, unwrapped | built-in 98 SE, `pentium_ii`, `windows_color_depth=8` | a walk in the forest, a fight with Bambiphoots; no plan yet | 112500 |
| Witchaven (1995) | `EGWH1.EXE`, ETTiNGRiNDER's rebuild of the engine | DOS | level 1; no plan yet | 60000 |
| Zanzarah (2002) | English 1.010 | built-in 98 SE, ToadForce, `pentium_iii`, 256 MB (`fixtures/zanzarah/toadforce.conf`) | `fixtures/zanzarah/first-room-play.plan.json`: a new game, the first room 25 s after the opening film | 112500, 1995-04-11 12:34:56 |

Scenes the tables name without a row here (the DOS sound and video
scenes, the older Win16 ones) have their settings in their fixture
README.

### Committed scenes

Each README has its scene's release, setup, limits and results. In the
tables above, a figure marked with the commit of a README's results
(405c7409 or f4c8e5f1, for two) is from these results. Such figures are
totals from power-on, so don't work out a rate from one of them; a
figure that a counter "adds" between two stops is the difference of two
totals.

| Program | README | Plan | Configurations | Hashes |
|---|---|---|---|---|
| 1st Person Pinball (1989) | [README](../fixtures/1st-person-pinball/README.md) | [`name-entry.plan.json`](../fixtures/1st-person-pinball/name-entry.plan.json) | [`ega.conf`](../fixtures/1st-person-pinball/ega.conf) | [`files.json`](../fixtures/1st-person-pinball/files.json) |
| ACM 1918 | [README](../fixtures/acm-1918/README.md) | [`intro.plan.json`](../fixtures/acm-1918/intro.plan.json) | [`voodoo3.conf`](../fixtures/acm-1918/voodoo3.conf) | [`files.json`](../fixtures/acm-1918/files.json) |
| Actua Soccer 2 (Packard Bell CD) | [README](../fixtures/actua-soccer-2/README.md) | [`d3d3-practice.plan.json`](../fixtures/actua-soccer-2/d3d3-practice.plan.json) | [`toadforce.conf`](../fixtures/actua-soccer-2/toadforce.conf) | [`files.json`](../fixtures/actua-soccer-2/files.json) |
| Age of Empires II: The Conquerors (CDs) | [README](../fixtures/age-of-empires-2/README.md) | [`aoc-menu.plan.json`](../fixtures/age-of-empires-2/aoc-menu.plan.json) | [`voodoo3.conf`](../fixtures/age-of-empires-2/voodoo3.conf) | [`files.json`](../fixtures/age-of-empires-2/files.json) |
| Alien Legacy 1.10 (CD) | [README](../fixtures/alien-legacy/README.md) | [`install-solar.plan.json`](../fixtures/alien-legacy/install-solar.plan.json) | [`sb16-gus.conf`](../fixtures/alien-legacy/sb16-gus.conf) | [`files.json`](../fixtures/alien-legacy/files.json) |
| Alien Logic (CD) | [README](../fixtures/alien-logic/README.md) | [`intro.plan.json`](../fixtures/alien-logic/intro.plan.json) | [`svga.conf`](../fixtures/alien-logic/svga.conf) | [`files.json`](../fixtures/alien-logic/files.json) |
| Aliens: A Comic Book Adventure 1.01 (CD) | [README](../fixtures/aliens-a-comic-book-adventure/README.md) | [`second-run.plan.json`](../fixtures/aliens-a-comic-book-adventure/second-run.plan.json) | [`sb16.conf`](../fixtures/aliens-a-comic-book-adventure/sb16.conf) | [`files.json`](../fixtures/aliens-a-comic-book-adventure/files.json) |
| American McGee's Alice 1.0 | [README](../fixtures/american-mcgees-alice/README.md) | [`garden1.plan.json`](../fixtures/american-mcgees-alice/garden1.plan.json) | [`toadforce.conf`](../fixtures/american-mcgees-alice/toadforce.conf) | [`files.json`](../fixtures/american-mcgees-alice/files.json) |
| Amok (CD) | [README](../fixtures/amok/README.md) | [`level1-dos.plan.json`](../fixtures/amok/level1-dos.plan.json), [`level1-win.plan.json`](../fixtures/amok/level1-win.plan.json), [`dxsetup.plan.json`](../fixtures/amok/dxsetup.plan.json) | [`dos.conf`](../fixtures/amok/dos.conf), [`voodoo3.conf`](../fixtures/amok/voodoo3.conf) | [`files.json`](../fixtures/amok/files.json) |
| Beasts and Bumpkins | [README](../fixtures/beasts-and-bumpkins/README.md) | [`mission1.plan.json`](../fixtures/beasts-and-bumpkins/mission1.plan.json) | [`s3.conf`](../fixtures/beasts-and-bumpkins/s3.conf) | [`files.json`](../fixtures/beasts-and-bumpkins/files.json) |
| Beetle Crazy Cup (2000) | [README](../fixtures/beetle-crazy-cup/README.md) | [`urock-race.plan.json`](../fixtures/beetle-crazy-cup/urock-race.plan.json) | [`game.conf`](../fixtures/beetle-crazy-cup/game.conf) | [`files.json`](../fixtures/beetle-crazy-cup/files.json) |
| Biosys | [README](../fixtures/biosys/README.md) | [`game.plan.json`](../fixtures/biosys/game.plan.json) | [`voodoo3.conf`](../fixtures/biosys/voodoo3.conf) | [`files.json`](../fixtures/biosys/files.json) |
| Black & White (USA rerelease CD) | [README](../fixtures/black-and-white/README.md) | [`prologue.plan.json`](../fixtures/black-and-white/prologue.plan.json) | [`toadforce.conf`](../fixtures/black-and-white/toadforce.conf) | [`files.json`](../fixtures/black-and-white/files.json) |
| Bugfixed (ACME, 1994) | [README](../fixtures/bugfixed/README.md) | [`demo.plan.json`](../fixtures/bugfixed/demo.plan.json) | [`dos.conf`](../fixtures/bugfixed/dos.conf) | [`files.json`](../fixtures/bugfixed/files.json) |
| Carmageddon II (European Sold Out CD) | [README](../fixtures/carmageddon-2/README.md) | [`nice-beaver.plan.json`](../fixtures/carmageddon-2/nice-beaver.plan.json) | [`voodoo3.conf`](../fixtures/carmageddon-2/voodoo3.conf) | [`files.json`](../fixtures/carmageddon-2/files.json) |
| CHIP CD-ROM 2 (1995) | [README](../fixtures/chip-cd-rom-2/README.md) | [`front-end.plan.json`](../fixtures/chip-cd-rom-2/front-end.plan.json), [`out-of-this-world-demo.plan.json`](../fixtures/chip-cd-rom-2/out-of-this-world-demo.plan.json) | [`win.conf`](../fixtures/chip-cd-rom-2/win.conf), [`2x.conf`](../fixtures/chip-cd-rom-2/2x.conf) | [`files.json`](../fixtures/chip-cd-rom-2/files.json) |
| Civilization 474.03 | [README](../fixtures/civilization/README.md) | [`new-game.plan.json`](../fixtures/civilization/new-game.plan.json), [`cd-save.plan.json`](../fixtures/civilization/cd-save.plan.json) | [`svga.conf`](../fixtures/civilization/svga.conf), [`cd.conf`](../fixtures/civilization/cd.conf) | [`files.json`](../fixtures/civilization/files.json), [`cd-save.files.json`](../fixtures/civilization/cd-save.files.json) |
| Civilization II (CD) | [README](../fixtures/civilization-2/README.md) | [`civilopedia.plan.json`](../fixtures/civilization-2/civilopedia.plan.json) | [`game.conf`](../fixtures/civilization-2/game.conf) | [`files.json`](../fixtures/civilization-2/files.json) |
| Civilization II: Multiplayer Gold Edition 1.0 | [README](../fixtures/civilization-2-multiplayer-gold/README.md) | [`indeo.plan.json`](../fixtures/civilization-2-multiplayer-gold/indeo.plan.json), [`intro.plan.json`](../fixtures/civilization-2-multiplayer-gold/intro.plan.json), [`setup.plan.json`](../fixtures/civilization-2-multiplayer-gold/setup.plan.json) | [`voodoo3.conf`](../fixtures/civilization-2-multiplayer-gold/voodoo3.conf) | [`files.json`](../fixtures/civilization-2-multiplayer-gold/files.json) |
| Colin McRae Rally (1998) | [README](../fixtures/colin-mcrae-rally/README.md) | [`film.plan.json`](../fixtures/colin-mcrae-rally/film.plan.json) | [`voodoo3.conf`](../fixtures/colin-mcrae-rally/voodoo3.conf) | [`files.json`](../fixtures/colin-mcrae-rally/files.json) |
| Crystals of Arborea (1990, GOG) | [README](../fixtures/crystals-of-arborea/README.md) | [`start.plan.json`](../fixtures/crystals-of-arborea/start.plan.json) | [`dos.conf`](../fixtures/crystals-of-arborea/dos.conf) | [`files.json`](../fixtures/crystals-of-arborea/files.json) |
| Cyberswine | [README](../fixtures/cyberswine/README.md) | [`intro.plan.json`](../fixtures/cyberswine/intro.plan.json) | [`voodoo3.conf`](../fixtures/cyberswine/voodoo3.conf) | [`files.json`](../fixtures/cyberswine/files.json) |
| Deadlock II: Shrine Wars 1.0 (CD) | [README](../fixtures/deadlock-2/README.md) | [`tutorial-chat.plan.json`](../fixtures/deadlock-2/tutorial-chat.plan.json) | [`voodoo3.conf`](../fixtures/deadlock-2/voodoo3.conf) | [`files.json`](../fixtures/deadlock-2/files.json) |
| Demolition Racer (European CD) | [README](../fixtures/demolition-racer/README.md) | [`race-a68d9c59.plan.json`](../fixtures/demolition-racer/race-a68d9c59.plan.json) | [`voodoo3.conf`](../fixtures/demolition-racer/voodoo3.conf) | [`files.json`](../fixtures/demolition-racer/files.json) |
| Diablo (CD, 2000 rerelease) | [README](../fixtures/diablo/README.md) | [`tristram.plan.json`](../fixtures/diablo/tristram.plan.json) | [`voodoo3.conf`](../fixtures/diablo/voodoo3.conf) | [`files.json`](../fixtures/diablo/files.json) |
| Silent Hill 2 (US CD) | [README](../fixtures/silent-hill-2/README.md) | [`setup-space.plan.json`](../fixtures/silent-hill-2/setup-space.plan.json) | [`toadforce.conf`](../fixtures/silent-hill-2/toadforce.conf) | [`files.json`](../fixtures/silent-hill-2/files.json) |
| Silent Hunter II (US CD) | [README](../fixtures/silent-hunter-ii/README.md) | [`sea.plan.json`](../fixtures/silent-hunter-ii/sea.plan.json) | [`software.conf`](../fixtures/silent-hunter-ii/software.conf), [`opengl.conf`](../fixtures/silent-hunter-ii/opengl.conf) | [`files.json`](../fixtures/silent-hunter-ii/files.json) |
| The Elder Scrolls Adventures: Redguard (1998) | [README](../fixtures/elder-scrolls-redguard/README.md) | [`ship-fight.plan.json`](../fixtures/elder-scrolls-redguard/ship-fight.plan.json) | [`game.conf`](../fixtures/elder-scrolls-redguard/game.conf) | [`files.json`](../fixtures/elder-scrolls-redguard/files.json) |
| Earthworm Jim 3D (GOG) | [README](../fixtures/earthworm-jim-3d/README.md) | [`dialogue.plan.json`](../fixtures/earthworm-jim-3d/dialogue.plan.json) | [`voodoo3.conf`](../fixtures/earthworm-jim-3d/voodoo3.conf), [`toadforce.conf`](../fixtures/earthworm-jim-3d/toadforce.conf) | [`files.json`](../fixtures/earthworm-jim-3d/files.json) |
| Enemy Infestation (CD) | [README](../fixtures/enemy-infestation/README.md) | [`prologue-credits.plan.json`](../fixtures/enemy-infestation/prologue-credits.plan.json), [`setup.plan.json`](../fixtures/enemy-infestation/setup.plan.json) | [`voodoo3-game.conf`](../fixtures/enemy-infestation/voodoo3-game.conf), [`voodoo3.conf`](../fixtures/enemy-infestation/voodoo3.conf) | [`files.json`](../fixtures/enemy-infestation/files.json), [`prologue-credits.files.json`](../fixtures/enemy-infestation/prologue-credits.files.json) |
| Enemy Nations (CD, installed) | [README](../fixtures/enemy-nations/README.md) | [`start.plan.json`](../fixtures/enemy-nations/start.plan.json) | [`toadforce.conf`](../fixtures/enemy-nations/toadforce.conf) | [`files.json`](../fixtures/enemy-nations/files.json) |
| F1 Championship Season 2000 1.0 (English CD) | [README](../fixtures/f1-championship-season-2000/README.md) | [`quick-race.plan.json`](../fixtures/f1-championship-season-2000/quick-race.plan.json) | [`voodoo3.conf`](../fixtures/f1-championship-season-2000/voodoo3.conf) | [`files.json`](../fixtures/f1-championship-season-2000/files.json) |
| Formula 1 (USA CD) | [README](../fixtures/formula-1/README.md) | [`title-menu.plan.json`](../fixtures/formula-1/title-menu.plan.json) | [`voodoo3.conf`](../fixtures/formula-1/voodoo3.conf) | [`files.json`](../fixtures/formula-1/files.json) |
| Fur Fighters 1.2 (CD) | [README](../fixtures/fur-fighters/README.md) | [`level-start.plan.json`](../fixtures/fur-fighters/level-start.plan.json) | [`voodoo3.conf`](../fixtures/fur-fighters/voodoo3.conf) | [`files.json`](../fixtures/fur-fighters/files.json) |
| Open Watcom C/C++ 2.0 | [README](../fixtures/open-watcom/README.md) | [`compile.plan.json`](../fixtures/open-watcom/compile.plan.json) | [`builtin.conf`](../fixtures/open-watcom/builtin.conf) | [`files.json`](../fixtures/open-watcom/files.json) |
| Spearhead (European CD) | [README](../fixtures/spearhead/README.md) | [`mission-editor.plan.json`](../fixtures/spearhead/mission-editor.plan.json) | [`voodoo3.conf`](../fixtures/spearhead/voodoo3.conf) | [`files.json`](../fixtures/spearhead/files.json) |
| G-Police v1.18 (CD) | [README](../fixtures/g-police/README.md) | [`mission1.plan.json`](../fixtures/g-police/mission1.plan.json) | [`voodoo3.conf`](../fixtures/g-police/voodoo3.conf) | [`files.json`](../fixtures/g-police/files.json) |
| Giants: Citizen Kabuto 1.4 | [README](../fixtures/giants-citizen-kabuto/README.md) | [`beach-inland.plan.json`](../fixtures/giants-citizen-kabuto/beach-inland.plan.json) | [`toadforce.conf`](../fixtures/giants-citizen-kabuto/toadforce.conf), [`voodoo3.conf`](../fixtures/giants-citizen-kabuto/voodoo3.conf) | [`files.json`](../fixtures/giants-citizen-kabuto/files.json) |
| Glover (CD) | [README](../fixtures/glover/README.md) | [`title.plan.json`](../fixtures/glover/title.plan.json), [`config.plan.json`](../fixtures/glover/config.plan.json) | [`voodoo3.conf`](../fixtures/glover/voodoo3.conf), [`svga.conf`](../fixtures/glover/svga.conf) | [`title.files.json`](../fixtures/glover/title.files.json), [`files.json`](../fixtures/glover/files.json) |
| GLQuake 0.95 | [README](../fixtures/glquake/README.md) | [`timedemo.plan.json`](../fixtures/glquake/timedemo.plan.json) | [`toadforce.conf`](../fixtures/glquake/toadforce.conf) | [`files.json`](../fixtures/glquake/files.json) |
| The Gungan Frontier v1.0 (Windows CD) | [README](../fixtures/the-gungan-frontier/README.md) | [`training-opening.plan.json`](../fixtures/the-gungan-frontier/training-opening.plan.json) | [`s3.conf`](../fixtures/the-gungan-frontier/s3.conf) | [`files.json`](../fixtures/the-gungan-frontier/files.json) |
| Invention Studio (CD) | [README](../fixtures/invention-studio/README.md) | [`setup.plan.json`](../fixtures/invention-studio/setup.plan.json) | [`win98se.conf`](../fixtures/invention-studio/win98se.conf) | [`files.json`](../fixtures/invention-studio/files.json) |
| Inventor Labs (CD) | [README](../fixtures/inventor-labs/README.md) | [`setup.plan.json`](../fixtures/inventor-labs/setup.plan.json) | [`win98se.conf`](../fixtures/inventor-labs/win98se.conf) | [`files.json`](../fixtures/inventor-labs/files.json) |
| Inventor Labs (1996), CD launcher | [README](../fixtures/inventor-labs/dirdib/README.md) | [`launcher.plan.json`](../fixtures/inventor-labs/dirdib/launcher.plan.json) | [`launcher.conf`](../fixtures/inventor-labs/dirdib/launcher.conf) | [`files.json`](../fixtures/inventor-labs/dirdib/files.json) |
| Inventor Labs – Transportation (1997) | [README](../fixtures/inventor-labs-transportation/README.md) | [`signpost.plan.json`](../fixtures/inventor-labs-transportation/signpost.plan.json) | [`voodoo3.conf`](../fixtures/inventor-labs-transportation/voodoo3.conf) | [`files.json`](../fixtures/inventor-labs-transportation/files.json) |
| Ishar: Legend of the Fortress (1992, GOG) | [README](../fixtures/ishar-1/README.md) | [`start.plan.json`](../fixtures/ishar-1/start.plan.json) | [`dos.conf`](../fixtures/ishar-1/dos.conf) | [`files.json`](../fixtures/ishar-1/files.json) |
| Ishar 2: Messengers of Doom (1993, GOG) | [README](../fixtures/ishar-2/README.md) | [`start.plan.json`](../fixtures/ishar-2/start.plan.json) | [`dos.conf`](../fixtures/ishar-2/dos.conf) | [`files.json`](../fixtures/ishar-2/files.json) |
| Ishar 3: The Seven Gates of Infinity (1994, GOG) | [README](../fixtures/ishar-3/README.md) | [`start.plan.json`](../fixtures/ishar-3/start.plan.json) | [`dos.conf`](../fixtures/ishar-3/dos.conf) | [`files.json`](../fixtures/ishar-3/files.json) |
| Jane's F-15 1.02F (retail CD) | [README](../fixtures/janes-f15-flight/README.md) | [`takeoff.plan.json`](../fixtures/janes-f15-flight/takeoff.plan.json) | [`builtin.conf`](../fixtures/janes-f15-flight/builtin.conf) | [`files.json`](../fixtures/janes-f15-flight/files.json) |
| Jane's WWII Fighters 1.03F (OEM CDs) | [README](../fixtures/janes-wwii-fighters/README.md) | [`fly-now.plan.json`](../fixtures/janes-wwii-fighters/fly-now.plan.json) | [`voodoo3.conf`](../fixtures/janes-wwii-fighters/voodoo3.conf) | [`files.json`](../fixtures/janes-wwii-fighters/files.json) |
| Jungle Jack (CD, eXoDOS) | [README](../fixtures/jungle-jack/README.md) | none: [`scroll_check.py`](../fixtures/jungle-jack/scroll_check.py) is a live check | eXoDOS's `dosbox.conf`, imported | [`files.json`](../fixtures/jungle-jack/files.json) |
| Kawasaki Jet Ski Watercraft (CD) | [README](../fixtures/kawasaki-jet-ski/README.md) | [`d3d-race.plan.json`](../fixtures/kawasaki-jet-ski/d3d-race.plan.json) | [`voodoo3.conf`](../fixtures/kawasaki-jet-ski/voodoo3.conf) | [`files.json`](../fixtures/kawasaki-jet-ski/files.json) |
| Knights of Xentar (CD) | [README](../fixtures/knights-of-xentar/README.md) | [`title-newgame.plan.json`](../fixtures/knights-of-xentar/title-newgame.plan.json) | [`dos.conf`](../fixtures/knights-of-xentar/dos.conf) | [`files.json`](../fixtures/knights-of-xentar/files.json) |
| Leadfoot (CD) | [README](../fixtures/leadfoot/README.md) | [`d3d-race.plan.json`](../fixtures/leadfoot/d3d-race.plan.json), [`glide-race.plan.json`](../fixtures/leadfoot/glide-race.plan.json) | [`voodoo3.conf`](../fixtures/leadfoot/voodoo3.conf) | [`files.json`](../fixtures/leadfoot/files.json) |
| LEGO Island (English CD) | [README](../fixtures/lego-island/README.md) | [`startup.plan.json`](../fixtures/lego-island/startup.plan.json) | [`game-voodoo3.conf`](../fixtures/lego-island/game-voodoo3.conf) | [`startup.files.json`](../fixtures/lego-island/startup.files.json) |
| LEGOLAND (English CD) | [README](../fixtures/legoland/README.md) | [`startup.plan.json`](../fixtures/legoland/startup.plan.json) | [`voodoo3.conf`](../fixtures/legoland/voodoo3.conf) | [`files.json`](../fixtures/legoland/files.json) |
| Luftwaffe Commander 1.0 (US CD) | [README](../fixtures/luftwaffe-commander/README.md) | [`flynow.plan.json`](../fixtures/luftwaffe-commander/flynow.plan.json) | [`voodoo3.conf`](../fixtures/luftwaffe-commander/voodoo3.conf) | [`files.json`](../fixtures/luftwaffe-commander/files.json) |
| M1 Tank Platoon II (US CD) | [README](../fixtures/m1-tank-platoon-2/README.md) | [`glide-battle.plan.json`](../fixtures/m1-tank-platoon-2/glide-battle.plan.json) | [`voodoo3.conf`](../fixtures/m1-tank-platoon-2/voodoo3.conf) | [`files.json`](../fixtures/m1-tank-platoon-2/files.json) |
| MageSlayer (CD) | [README](../fixtures/mageslayer/README.md) | [`demos.plan.json`](../fixtures/mageslayer/demos.plan.json) | [`voodoo3.conf`](../fixtures/mageslayer/voodoo3.conf) | [`files.json`](../fixtures/mageslayer/files.json) |
| Magic and Mayhem (CD) | [README](../fixtures/magic-and-mayhem/README.md) | [`menu.plan.json`](../fixtures/magic-and-mayhem/menu.plan.json), [`installed/battle.plan.json`](../fixtures/magic-and-mayhem/installed/battle.plan.json), [`installed/music-volume.plan.json`](../fixtures/magic-and-mayhem/installed/music-volume.plan.json) | [`voodoo3.conf`](../fixtures/magic-and-mayhem/voodoo3.conf), [`installed/s3.conf`](../fixtures/magic-and-mayhem/installed/s3.conf) | [`files.json`](../fixtures/magic-and-mayhem/files.json), [`installed/files.json`](../fixtures/magic-and-mayhem/installed/files.json) |
| Magic: The Gathering - BattleMage (CD) | [README](../fixtures/mtg-battlemage/README.md) | [`intro.plan.json`](../fixtures/mtg-battlemage/intro.plan.json), [`campaign.plan.json`](../fixtures/mtg-battlemage/campaign.plan.json) | [`toadforce.conf`](../fixtures/mtg-battlemage/toadforce.conf) | [`files.json`](../fixtures/mtg-battlemage/files.json) |
| The Magic School Bus Explores the Solar System | [README](../fixtures/magic-school-bus-solar-system/README.md) | [`moon-notebook.plan.json`](../fixtures/magic-school-bus-solar-system/moon-notebook.plan.json) | [`win98se.conf`](../fixtures/magic-school-bus-solar-system/win98se.conf), [`win98se-noskip.conf`](../fixtures/magic-school-bus-solar-system/win98se-noskip.conf) | [`files.json`](../fixtures/magic-school-bus-solar-system/files.json) |
| Mario Teaches Typing 2 (CD) | [README](../fixtures/mario-teaches-typing-2/README.md) | [`launcher.plan.json`](../fixtures/mario-teaches-typing-2/launcher.plan.json) | [`game.conf`](../fixtures/mario-teaches-typing-2/game.conf) | [`files.json`](../fixtures/mario-teaches-typing-2/files.json) |
| MechCommander Gold (Europe CD) | [README](../fixtures/mechcommander-gold/README.md) | [`mission-editor-terrains.plan.json`](../fixtures/mechcommander-gold/mission-editor-terrains.plan.json) | [`voodoo3.conf`](../fixtures/mechcommander-gold/voodoo3.conf) | [`files.json`](../fixtures/mechcommander-gold/files.json) |
| MechCommander 2 (USA CD) | [README](../fixtures/mechcommander-2/README.md) | [`main-menu.plan.json`](../fixtures/mechcommander-2/main-menu.plan.json) | [`voodoo3.conf`](../fixtures/mechcommander-2/voodoo3.conf) | [`files.json`](../fixtures/mechcommander-2/files.json) |
| MechWarrior 3 (USA CD) | [README](../fixtures/mechwarrior-3/README.md) | [`big-lake-toadforce.plan.json`](../fixtures/mechwarrior-3/big-lake-toadforce.plan.json), [`big-lake-voodoo3.plan.json`](../fixtures/mechwarrior-3/big-lake-voodoo3.plan.json) | [`toadforce-opengl.conf`](../fixtures/mechwarrior-3/toadforce-opengl.conf), [`toadforce.conf`](../fixtures/mechwarrior-3/toadforce.conf), [`voodoo3-opengl.conf`](../fixtures/mechwarrior-3/voodoo3-opengl.conf), [`voodoo3.conf`](../fixtures/mechwarrior-3/voodoo3.conf) | [`files.json`](../fixtures/mechwarrior-3/files.json) |
| MechWarrior 4: Mercenaries (USA 2CD) | [README](../fixtures/mechwarrior-4-mercenaries/README.md) | [`instant-action.plan.json`](../fixtures/mechwarrior-4-mercenaries/instant-action.plan.json) | [`voodoo3.conf`](../fixtures/mechwarrior-4-mercenaries/voodoo3.conf) | [`files.json`](../fixtures/mechwarrior-4-mercenaries/files.json) |
| MechWarrior 4: Vengeance (USA 2CD) | [README](../fixtures/mechwarrior-4-vengeance/README.md) | [`fight-toadforce.plan.json`](../fixtures/mechwarrior-4-vengeance/fight-toadforce.plan.json), [`fight-voodoo3.plan.json`](../fixtures/mechwarrior-4-vengeance/fight-voodoo3.plan.json), [`roster.plan.json`](../fixtures/mechwarrior-4-vengeance/roster.plan.json) | [`toadforce-opengl.conf`](../fixtures/mechwarrior-4-vengeance/toadforce-opengl.conf), [`toadforce.conf`](../fixtures/mechwarrior-4-vengeance/toadforce.conf), [`voodoo3-opengl.conf`](../fixtures/mechwarrior-4-vengeance/voodoo3-opengl.conf), [`voodoo3.conf`](../fixtures/mechwarrior-4-vengeance/voodoo3.conf) | [`files.json`](../fixtures/mechwarrior-4-vengeance/files.json) |
| MDK2 (CD) | [README](../fixtures/mdk2/README.md) | [`demo.plan.json`](../fixtures/mdk2/demo.plan.json) | [`toadforce.conf`](../fixtures/mdk2/toadforce.conf) | [`files.json`](../fixtures/mdk2/files.json) |
| Men in Black: The Game (CD) | [README](../fixtures/men-in-black/README.md) | [`hallway.plan.json`](../fixtures/men-in-black/hallway.plan.json) | [`voodoo3.conf`](../fixtures/men-in-black/voodoo3.conf) | [`files.json`](../fixtures/men-in-black/files.json) |
| Memphis Math: Treasure of the Tombs | [README](../fixtures/memphis-math/README.md) | [`install-dialog.plan.json`](../fixtures/memphis-math/install-dialog.plan.json), [`install-vfw.plan.json`](../fixtures/memphis-math/install-vfw.plan.json), [`login-objective.plan.json`](../fixtures/memphis-math/login-objective.plan.json), [`opening-story.plan.json`](../fixtures/memphis-math/opening-story.plan.json) | [`svga.conf`](../fixtures/memphis-math/svga.conf), [`game.conf`](../fixtures/memphis-math/game.conf) | [`files.json`](../fixtures/memphis-math/files.json), [`login-objective.files.json`](../fixtures/memphis-math/login-objective.files.json), [`opening-story.files.json`](../fixtures/memphis-math/opening-story.files.json) |
| Metal Gear Solid (US CDs) | [README](../fixtures/metal-gear-solid/README.md) | [`setup.plan.json`](../fixtures/metal-gear-solid/setup.plan.json), [`title.plan.json`](../fixtures/metal-gear-solid/title.plan.json), [`vr-alert.plan.json`](../fixtures/metal-gear-solid/vr-alert.plan.json) | [`voodoo3.conf`](../fixtures/metal-gear-solid/voodoo3.conf), [`verite.conf`](../fixtures/metal-gear-solid/verite.conf), [`s3.conf`](../fixtures/metal-gear-solid/s3.conf) | [`files.json`](../fixtures/metal-gear-solid/files.json), [`title.files.json`](../fixtures/metal-gear-solid/title.files.json), [`vr-alert.files.json`](../fixtures/metal-gear-solid/vr-alert.files.json) |
| Microsoft Dinosaurs (Japanese CD) | [README](../fixtures/microsoft-dinosaurs-jp/README.md) | [`setup-mnemonics.plan.json`](../fixtures/microsoft-dinosaurs-jp/setup-mnemonics.plan.json) | [`win98se.conf`](../fixtures/microsoft-dinosaurs-jp/win98se.conf) | [`files.json`](../fixtures/microsoft-dinosaurs-jp/files.json) |
| Montezuma's Return (Sold Out CD) | [README](../fixtures/montezumas-return/README.md) | [`glide-menus.plan.json`](../fixtures/montezumas-return/glide-menus.plan.json), [`disc-menu.plan.json`](../fixtures/montezumas-return/disc-menu.plan.json) | [`voodoo3.conf`](../fixtures/montezumas-return/voodoo3.conf), [`disc-menu.conf`](../fixtures/montezumas-return/disc-menu.conf) | [`files.json`](../fixtures/montezumas-return/files.json) |
| Myth II 1.3 with Project Magma 1.8.5 | [README](../fixtures/myth-2/README.md) | [`willow-creek-play.plan.json`](../fixtures/myth-2/willow-creek-play.plan.json) | [`toadforce.conf`](../fixtures/myth-2/toadforce.conf) | [`files.json`](../fixtures/myth-2/files.json) |
| Myth III 1.3.1 | [README](../fixtures/myth-3/README.md) | [`yursgrad-battle-450k.plan.json`](../fixtures/myth-3/yursgrad-battle-450k.plan.json), [`yursgrad-play.plan.json`](../fixtures/myth-3/yursgrad-play.plan.json) | [`toadforce.conf`](../fixtures/myth-3/toadforce.conf) | [`files.json`](../fixtures/myth-3/files.json) |
| NBA Live 2000 (CD) | [README](../fixtures/nba-live-2000/README.md) | [`opening.plan.json`](../fixtures/nba-live-2000/opening.plan.json) | [`voodoo3.conf`](../fixtures/nba-live-2000/voodoo3.conf) | [`files.json`](../fixtures/nba-live-2000/files.json) |
| NFL Football for Windows | [README](../fixtures/nfl-football/README.md) | [`title.plan.json`](../fixtures/nfl-football/title.plan.json), [`title-486.plan.json`](../fixtures/nfl-football/title-486.plan.json), [`practice-snap.plan.json`](../fixtures/nfl-football/practice-snap.plan.json), [`save-open.plan.json`](../fixtures/nfl-football/save-open.plan.json) | [`depth8.conf`](../fixtures/nfl-football/depth8.conf), [`depth16.conf`](../fixtures/nfl-football/depth16.conf), [`trio486.conf`](../fixtures/nfl-football/trio486.conf) | [`files.json`](../fixtures/nfl-football/files.json) |
| NHL 2000 (CD) | [README](../fixtures/nhl-2000/README.md) | [`opening.plan.json`](../fixtures/nhl-2000/opening.plan.json) | [`voodoo3.conf`](../fixtures/nhl-2000/voodoo3.conf) | [`files.json`](../fixtures/nhl-2000/files.json) |
| Nocturne (CD) | [README](../fixtures/nocturne/README.md) | [`opening.plan.json`](../fixtures/nocturne/opening.plan.json), [`volume1-hq.plan.json`](../fixtures/nocturne/volume1-hq.plan.json) | [`toadforce.conf`](../fixtures/nocturne/toadforce.conf) | [`files.json`](../fixtures/nocturne/files.json) |
| Outlaw Racers (Sold Out Software CD) | [README](../fixtures/outlaw-racers/README.md) | [`intro-film.plan.json`](../fixtures/outlaw-racers/intro-film.plan.json), [`menu-race.plan.json`](../fixtures/outlaw-racers/menu-race.plan.json), [`rain-race.plan.json`](../fixtures/outlaw-racers/rain-race.plan.json), [`setup95.plan.json`](../fixtures/outlaw-racers/setup95.plan.json) | [`voodoo3.conf`](../fixtures/outlaw-racers/voodoo3.conf), [`setup95.conf`](../fixtures/outlaw-racers/setup95.conf) | [`files.json`](../fixtures/outlaw-racers/files.json), [`setup95.files.json`](../fixtures/outlaw-racers/setup95.files.json) |
| Panzer Commander 1.0 (CD) | [README](../fixtures/panzer-commander/README.md) | [`training.plan.json`](../fixtures/panzer-commander/training.plan.json), [`turn.plan.json`](../fixtures/panzer-commander/turn.plan.json) | [`voodoo3.conf`](../fixtures/panzer-commander/voodoo3.conf), [`toadforce.conf`](../fixtures/panzer-commander/toadforce.conf), [`toadforce-gl.conf`](../fixtures/panzer-commander/toadforce-gl.conf) | [`files.json`](../fixtures/panzer-commander/files.json) |
| Pit Droids (CD 1.0) | [README](../fixtures/pit-droids/README.md) | [`intro.plan.json`](../fixtures/pit-droids/intro.plan.json) | [`voodoo3.conf`](../fixtures/pit-droids/voodoo3.conf) | [`files.json`](../fixtures/pit-droids/files.json) |
| Prehistorik (GOG) | [README](../fixtures/prehistorik/README.md) | [`level1-start-det10000.plan.json`](../fixtures/prehistorik/level1-start-det10000.plan.json) | [`s3.conf`](../fixtures/prehistorik/s3.conf) | [`files.json`](../fixtures/prehistorik/files.json) |
| Prehistorik 2 (GOG) | [README](../fixtures/prehistorik-2/README.md) | [`level1-start-det10000.plan.json`](../fixtures/prehistorik-2/level1-start-det10000.plan.json) | [`s3.conf`](../fixtures/prehistorik-2/s3.conf) | [`files.json`](../fixtures/prehistorik-2/files.json) |
| Project IGI (European rerelease CD) | [README](../fixtures/project-igi/README.md) | [`m1-play-800.plan.json`](../fixtures/project-igi/m1-play-800.plan.json), [`m1-play-tf.plan.json`](../fixtures/project-igi/m1-play-tf.plan.json) | [`toadforce.conf`](../fixtures/project-igi/toadforce.conf), [`voodoo3.conf`](../fixtures/project-igi/voodoo3.conf) | [`files.json`](../fixtures/project-igi/files.json) |
| Rage Rally (2000) | [README](../fixtures/rage-rally/README.md) | [`goldstone-race.plan.json`](../fixtures/rage-rally/goldstone-race.plan.json), [`setup.plan.json`](../fixtures/rage-rally/setup.plan.json) | [`game.conf`](../fixtures/rage-rally/game.conf), [`setup.conf`](../fixtures/rage-rally/setup.conf) | [`files.json`](../fixtures/rage-rally/files.json), [`setup.files.json`](../fixtures/rage-rally/setup.files.json) |
| Shipwreckers! (CD) | [README](../fixtures/shipwreckers/README.md) | [`harbour.plan.json`](../fixtures/shipwreckers/harbour.plan.json) | [`voodoo3.conf`](../fixtures/shipwreckers/voodoo3.conf) | [`files.json`](../fixtures/shipwreckers/files.json) |
| The Sims (CD) | [README](../fixtures/the-sims/README.md) | [`live.plan.json`](../fixtures/the-sims/live.plan.json), [`play.plan.json`](../fixtures/the-sims/play.plan.json) | [`toadforce.conf`](../fixtures/the-sims/toadforce.conf) | [`files.json`](../fixtures/the-sims/files.json) |
| The Sims 2 (US CD) | [README](../fixtures/the-sims-2/README.md) | [`neighborhood.plan.json`](../fixtures/the-sims-2/neighborhood.plan.json), [`lot.plan.json`](../fixtures/the-sims-2/lot.plan.json) | [`software.conf`](../fixtures/the-sims-2/software.conf), [`opengl.conf`](../fixtures/the-sims-2/opengl.conf) | [`files.json`](../fixtures/the-sims-2/files.json) |
| SimTower demo | [README](../fixtures/simtower-demo/README.md) | [`setup.plan.json`](../fixtures/simtower-demo/setup.plan.json) | [`svga.conf`](../fixtures/simtower-demo/svga.conf) | [`files.json`](../fixtures/simtower-demo/files.json) |
| Skipper & Skito: 1,2,3 (German CD) | [README](../fixtures/skipper-and-skito-123/README.md) | [`print.plan.json`](../fixtures/skipper-and-skito-123/print.plan.json), [`klopaedie.plan.json`](../fixtures/skipper-and-skito-123/klopaedie.plan.json) | [`win98.conf`](../fixtures/skipper-and-skito-123/win98.conf) | [`files.json`](../fixtures/skipper-and-skito-123/files.json) |
| Soldier of Fortune II: Double Helix Gold 1.03 (GOG) | [README](../fixtures/soldier-of-fortune-2/README.md) | [`opening-cutscenes.plan.json`](../fixtures/soldier-of-fortune-2/opening-cutscenes.plan.json) | [`toadforce.conf`](../fixtures/soldier-of-fortune-2/toadforce.conf) | [`files.json`](../fixtures/soldier-of-fortune-2/files.json) |
| Sorry! (CD, 1998) | [README](../fixtures/sorry/README.md) | [`four-computers.plan.json`](../fixtures/sorry/four-computers.plan.json) | [`voodoo3.conf`](../fixtures/sorry/voodoo3.conf) | [`files.json`](../fixtures/sorry/files.json) |
| Space Empires II 1.5 (shareware) | [README](../fixtures/space-empires-2/README.md) | [`new-game.plan.json`](../fixtures/space-empires-2/new-game.plan.json) | [`win16.conf`](../fixtures/space-empires-2/win16.conf) | [`files.json`](../fixtures/space-empires-2/files.json) |
| Star Wars: Anakin's Speedway 1.0 (CD) | [README](../fixtures/anakin-speedway/driving/README.md) | [`driving.plan.json`](../fixtures/anakin-speedway/driving/driving.plan.json) | [`voodoo3.conf`](../fixtures/anakin-speedway/driving/voodoo3.conf) | [`files.json`](../fixtures/anakin-speedway/driving/files.json) |
| Star Wars: Jar Jar's Journey Adventure Book (CD) | [README](../fixtures/jar-jars-journey/README.md) | [`setup.plan.json`](../fixtures/jar-jars-journey/setup.plan.json), [`yoda-demo-setup.plan.json`](../fixtures/jar-jars-journey/yoda-demo-setup.plan.json) | [`win.conf`](../fixtures/jar-jars-journey/win.conf) | [`files.json`](../fixtures/jar-jars-journey/files.json) |
| Star Wars: Rebel Assault II (CD, 1996 rerelease) | [README](../fixtures/rebel-assault-2/README.md) | [`pause.plan.json`](../fixtures/rebel-assault-2/pause.plan.json), [`autodetect.plan.json`](../fixtures/rebel-assault-2/autodetect.plan.json) | [`setup.conf`](../fixtures/rebel-assault-2/setup.conf), [`nodpmi.conf`](../fixtures/rebel-assault-2/nodpmi.conf) | [`pause.files.json`](../fixtures/rebel-assault-2/pause.files.json), [`files.json`](../fixtures/rebel-assault-2/files.json) |
| Star Wars: Yoda Stories (CD) | [README](../fixtures/star-wars-yoda-stories/README.md) | [`dagobah.plan.json`](../fixtures/star-wars-yoda-stories/dagobah.plan.json), [`save-load.plan.json`](../fixtures/star-wars-yoda-stories/save-load.plan.json) | [`svga.conf`](../fixtures/star-wars-yoda-stories/svga.conf) | [`files.json`](../fixtures/star-wars-yoda-stories/files.json) |
| Stratosphere: Conquest of the Skies (CD) | [README](../fixtures/stratosphere/README.md) | [`flying.plan.json`](../fixtures/stratosphere/flying.plan.json) | [`voodoo3.conf`](../fixtures/stratosphere/voodoo3.conf) | [`files.json`](../fixtures/stratosphere/files.json) |
| The Monuments of Mars | [README](../fixtures/the-monuments-of-mars/README.md) | [`title-level.plan.json`](../fixtures/the-monuments-of-mars/title-level.plan.json) | [`mars1.conf`](../fixtures/the-monuments-of-mars/mars1.conf) to [`mars4.conf`](../fixtures/the-monuments-of-mars/mars4.conf) | [`files.json`](../fixtures/the-monuments-of-mars/files.json) |
| The Tone Rebellion 1.31E | [README](../fixtures/the-tone-rebellion/README.md) | [`menu.plan.json`](../fixtures/the-tone-rebellion/menu.plan.json), [`islands.plan.json`](../fixtures/the-tone-rebellion/islands.plan.json) | [`voodoo3.conf`](../fixtures/the-tone-rebellion/voodoo3.conf) | [`files.json`](../fixtures/the-tone-rebellion/files.json) |
| The Vampire's Coffin (CD) | [README](../fixtures/the-vampires-coffin/README.md) | [`opening.plan.json`](../fixtures/the-vampires-coffin/opening.plan.json) | [`max.conf`](../fixtures/the-vampires-coffin/max.conf), [`2x.conf`](../fixtures/the-vampires-coffin/2x.conf) | [`files.json`](../fixtures/the-vampires-coffin/files.json) |
| Test Drive 4 (1997) | [README](../fixtures/test-drive-4/README.md) | [`race.plan.json`](../fixtures/test-drive-4/race.plan.json) | [`voodoo3-opengl.conf`](../fixtures/test-drive-4/voodoo3-opengl.conf), [`voodoo3.conf`](../fixtures/test-drive-4/voodoo3.conf) | [`files.json`](../fixtures/test-drive-4/files.json) |
| Timon & Pumbaa's Jungle Games (CD) | [README](../fixtures/timon-and-pumbaas-jungle-games/README.md) | [`pinball.plan.json`](../fixtures/timon-and-pumbaas-jungle-games/pinball.plan.json) | [`win98se.conf`](../fixtures/timon-and-pumbaas-jungle-games/win98se.conf) | [`files.json`](../fixtures/timon-and-pumbaas-jungle-games/files.json) |
| Tonka Construction (July 1996 CD) | [README](../fixtures/tonka-construction/README.md) | [`intro.plan.json`](../fixtures/tonka-construction/intro.plan.json) | [`wing.conf`](../fixtures/tonka-construction/wing.conf) | [`files.json`](../fixtures/tonka-construction/files.json) |
| Tonka Construction 2 (1999) | [README](../fixtures/tonka-construction-2/README.md) | [`desert.plan.json`](../fixtures/tonka-construction-2/desert.plan.json) | [`win98se.conf`](../fixtures/tonka-construction-2/win98se.conf) | [`files.json`](../fixtures/tonka-construction-2/files.json) |
| Ultima I - The First Age of Darkness (1986) | [README](../fixtures/ultima-1/README.md) | [`new-game.plan.json`](../fixtures/ultima-1/new-game.plan.json) | [`ega.conf`](../fixtures/ultima-1/ega.conf) | [`files.json`](../fixtures/ultima-1/files.json) |
| Ultima VII Part Two: Serpent Isle (GOG) | [README](../fixtures/serpent-isle/README.md) | [`start.plan.json`](../fixtures/serpent-isle/start.plan.json), [`walk.plan.json`](../fixtures/serpent-isle/walk.plan.json) | [`voodoo3.conf`](../fixtures/serpent-isle/voodoo3.conf), [`dos.conf`](../fixtures/serpent-isle/dos.conf) | [`files.json`](../fixtures/serpent-isle/files.json) |
| Ultima VIII: Pagan (GOG) | [README](../fixtures/ultima-viii-pagan/README.md) | [`second-run.plan.json`](../fixtures/ultima-viii-pagan/second-run.plan.json) | [`sbpro.conf`](../fixtures/ultima-viii-pagan/sbpro.conf) | [`files.json`](../fixtures/ultima-viii-pagan/files.json) |
| Ultimate Domain (CD) | [README](../fixtures/ultimate-domain/README.md) | [`new-game.plan.json`](../fixtures/ultimate-domain/new-game.plan.json) | [`default.conf`](../fixtures/ultimate-domain/default.conf) | [`files.json`](../fixtures/ultimate-domain/files.json) |
| UltraFighters (CD) | [README](../fixtures/ultrafighters/README.md) | [`training-flight.plan.json`](../fixtures/ultrafighters/training-flight.plan.json) | [`game.conf`](../fixtures/ultrafighters/game.conf) | [`files.json`](../fixtures/ultrafighters/files.json) |
| Wages of War (CD) | [README](../fixtures/wages-of-war/README.md) | [`setup.plan.json`](../fixtures/wages-of-war/setup.plan.json) | [`voodoo3.conf`](../fixtures/wages-of-war/voodoo3.conf) | [`files.json`](../fixtures/wages-of-war/files.json) |
| Wages of War (CD), installed | [README](../fixtures/wages-of-war-installed/README.md) | [`intro.plan.json`](../fixtures/wages-of-war-installed/intro.plan.json) | [`voodoo3.conf`](../fixtures/wages-of-war-installed/voodoo3.conf) | [`files.json`](../fixtures/wages-of-war-installed/files.json) |
| Warhammer: Dark Omen (CD) | [README](../fixtures/warhammer-dark-omen/README.md) | [`cpu-tutorial.plan.json`](../fixtures/warhammer-dark-omen/cpu-tutorial.plan.json) | [`toadforce.conf`](../fixtures/warhammer-dark-omen/toadforce.conf) | [`files.json`](../fixtures/warhammer-dark-omen/files.json) |
| Where in the U.S.A. is Carmen Sandiego? 3.5.3 (CD) | [README](../fixtures/where-in-the-usa-is-carmen-sandiego/README.md) | [`setup-menu.plan.json`](../fixtures/where-in-the-usa-is-carmen-sandiego/setup-menu.plan.json) | [`voodoo3.conf`](../fixtures/where-in-the-usa-is-carmen-sandiego/voodoo3.conf) | [`files.json`](../fixtures/where-in-the-usa-is-carmen-sandiego/files.json) |
| Wizardry VII (GOG Wizardry Gold's DOS extra) | [README](../fixtures/wizardry-7/README.md) | [`menu.plan.json`](../fixtures/wizardry-7/menu.plan.json) | [`vga.conf`](../fixtures/wizardry-7/vga.conf) | [`files.json`](../fixtures/wizardry-7/files.json) |
| Zanzarah 1.010 (English) | [README](../fixtures/zanzarah/README.md) | [`first-room-play.plan.json`](../fixtures/zanzarah/first-room-play.plan.json) | [`toadforce.conf`](../fixtures/zanzarah/toadforce.conf) | [`files.json`](../fixtures/zanzarah/files.json) |
