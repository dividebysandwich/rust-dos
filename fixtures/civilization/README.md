# Civilization (1991), version 474.03

## Release and setup

The title screen gives version 474.03, and the files are dated 30
September 1996. `files.json` has the XXH3-128 of every file in the
installed game's folder, which has no subfolders.

- `--arg game=DIR` is the installed game's folder, which is C: in the
  machine.

## Scene: new-game

    python fixtures/run.py fixtures/civilization/new-game.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `CIV.EXE` from `[autoexec]`. It presses 2 (MCGA) at
  6 s, 1 (no sound) at 7 s, 1 (mouse and keyboard) at 8 s, Space at
  20 s to skip the credits and Enter at 24 s for "Start a New Game". The
  stops are from 3 to 26.6 s, and the game is making the world at the
  last one.
- **Setup:** `svga.conf`, the emulator's default machine (checked at
  every stop to be `svga`), with the game's folder as C: with an
  overlay. 10000 cycles, from 1991-12-01 12:00:00.
- **Named answers:** at every stop, the running program and the clock
  (`activity.clock`), the general and segment registers, EIP and
  EFLAGS, and the first megabyte of memory. The memory is the reason
  for the size of each stop's `answers-*.json`, and `compare.py` prints
  a differing value whole, so send its output to a file when the memory
  can differ.

## Overriding rand()

`rand_override.py` plays the same plan with the C runtime's `rand()` in
`CIV.EXE` answered by the debug server's overrides
(`docs/llm-debugging.md`, "Run a function outside the guest"). It takes
run.py's arguments, with `--mode` and `--no-charge` added, and runs
run.py's code in the same process. The handler runs beside the runner
in two places: at the stop at 3000 ms it arms the override, and when
the machine stops at `rand()` while the runner waits for a stop, it
answers that call before the runner goes on. The rest is run.py's, so
its folder is a run that `compare.py` compares with a run of the plan.

    python fixtures/civilization/rand_override.py --mode MODE \
        fixtures/civilization/new-game.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- `reimpl`: the handler computes `rand()` and the long multiply it calls,
  writes the seed, AX, DX, BX, CX, the flags and the stack bytes below
  SP that the two functions leave, and charges 32 clock counts, the
  instructions they run.
- `callback`: the handler has the guest's multiply do the multiply,
  through `POST /api/overrides/call`, and charges `rand()`'s own 14.
- `original`: every call is answered with `{"original": true}`.
- `--no-charge` (with `reimpl` or `callback`): no charge, so emulated
  time falls behind the original's at each call. That run is meant to
  differ.

`CIV.EXE` is packed, so `rand()` is in memory only once the program has
unpacked itself. The script has the addresses where this release, with
`svga.conf`, has it and the multiply at 3 s, and checks the XXH3-128 of
the first 32 bytes at each before it arms the override. Another release
or another `[autoexec]` fails that check, and the run is incomplete. The
guard bytes of the override are read from memory then. `result.json`
gets an `override` record with the mode, the charge, the calls answered
and the override's hits, which `compare.py` doesn't read: it doesn't
show which handler ran.

Compare each override run with a plain run of the same build:

    python fixtures/compare.py WORK/PLAIN WORK/NAME --repeat > diff.txt

### Results

Build: the release build of d295a6028, going by the commit that is built
into the program. The log saved with the build shows the workspace's
packages compiled from one checkout, and none reused. Two plain runs gave
the same results. The pictures show the graphics menu at 3 and 6 s, the
mouse menu at 8 s, the credits at 20 s, the main menu at 24 s and the
start of the world's making at 26.6 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 3000 | 3000000150 | 97112 | `c149aec27f4fe29e7e66a80bdc7cfd7b` | `06ef4ba6aff17b8bfbf6e43a406ed6d4` |
| 6000 | 6000000150 | 100827 | `c149aec27f4fe29e7e66a80bdc7cfd7b` | `1f8c4fe13676f3854e540ecc4baff97a` |
| 7000 | 7000000150 | 109956 | `22d4d4a326804fd012769c6358770eea` | `d481e5ed505edeb27af97189b220193e` |
| 8000 | 8000000150 | 112207 | `a9d0de0bc20377331cd56028f45d345a` | `2171e3d0692329a71a934587f8c328d0` |
| 20000 | 20000000050 | 115377353 | `d899687d28cd8a3ee5dd71e134b45e35` | `e167a361c178cf5c9c828d2c1e480737` |
| 24000 | 24000000050 | 155185280 | `7497f01cded4d26bdca0a306606baca6` | `6cf785d257746370ae580e7806e3b11a` |
| 26600 | 26600000050 | 180103724 | `5d93c4fab8851fa637554065a5d47152` | `14ccc110bc10abc6ada6da90a82fb535` |

The game calls `rand()` 209 times, all between 24 and 26.6 s, and every
override run answered all 209. Compared with a plain run, with
`compare.py --repeat`:

| Mode | Exit | What differs |
|---|---|---|
| `original` | 0 | nothing |
| `reimpl` | 22 | the instruction count at 26.6 s: 180097036, 6688 (209 x 32) fewer |
| `callback` | 22 | the instruction count at 26.6 s: 180100798, 2926 (209 x 14) fewer |
| `reimpl --no-charge` | 22 | the registers (EBX, ECX, EBP, ESP, EIP, EFLAGS) and the memory at 26.6 s |

In `reimpl` and `callback` the pictures, the clock, the registers and
the memory are the same at every stop, and only the instructions that
the handler ran in the guest's place are missing from the count. In
`callback` those are `rand()`'s own, since the guest's multiply ran.
Without the charge the instruction count comes out the same and the
pictures do too, but the timer interrupts land at other points of the
program, and the state at 26.6 s differs. That shows that the
comparison can fail.

## Scene: cd-save (the CD release)

MicroProse also sold the game on a CD with the same 172 files and no
installer: `CIV.EXE` is the same 474.03 as above, and only `READ.ME`
differs. The game runs from the disc and asks for a drive when it saves.
This scene runs it from the CD-ROM drive and saves there first, which
the drive refuses, then on C:.

    python fixtures/run.py fixtures/civilization/cd-save.plan.json \
        --setup cd --exe RUST-DOS --work WORK --name NAME \
        --arg disc=CUE --arg hd=EMPTY-DIR

- `--arg disc=CUE` is the disc's CUE sheet, with its one data track
  beside it, which is D:. `cd-save.files.json` has the XXH3-128 of
  both.
- `--arg hd=EMPTY-DIR` is a folder with no saved games in it, which the
  run copies and mounts as C:. `cd-save.files.json` lists the ten save
  slots, `CIVIL0.SVE` to `CIVIL9.SVE`, and `CIVIL0.MAP` as absent,
  since the save dialog shows what each slot holds.
- **What it runs:** `CIV.EXE` from D:, from `[autoexec]`. It waits for
  each of the three text-mode prompts and answers 3 (EGA), 5 (Roland
  MT-32) and 1 (mouse and keyboard). Every later stop comes a fixed
  time after the third prompt (`controls`): E in the credits for EARTH,
  Space twice to end the opening, Chieftain, 7 civilizations, the
  Romans, Caesar, the notes, B to found Rome, one turn, then Save Game
  on D:. The game can't make `CIVIL0.MAP` there (`Couldn't create ...
  CIVIL0.MAP` in the log), shows "Error writing map file." and "Game NOT
  saved.", and goes on. Save Game on C: then writes `CIVIL0.SVE` and
  `CIVIL0.MAP` and shows "Game has been saved." at the last stop, 119.82 s
  after the prompt (120 s from power-on in the runs below).
- **Setup:** `cd.conf`, the emulator's default machine (checked at every
  stop to be `svga`), with the MT-32's MIDI played on the built-in
  Ultrasound patches (`midisynth=gus`). The run has no MT-32 ROMs.
  10000 cycles, from 1994-12-01 12:00:00.
- **Named answers:** at every stop, the running program, the current
  drive, the video mode and the MIDI synthesizer and its sounding
  voices. The audio peak is saved too.

### Results

Build: the release build of a228473db, going by the commit that is built
into the program. Two runs gave the same results (`compare.py
--repeat`): the three prompts were met at 40, 110 and 180 ms, every stop
came at its time, and the pictures, answers and peaks were the same.
The mode is EGA (`Ega320x200`) from the first stop after the prompts,
and the MIDI voices are 1, 2, 8 and 23 at the stops in the opening, 10
at the leader's screen, and 0 on the map. The log has one
`Create File 'd:CIVIL0.map' Failed, Error=05`.

A third run, with `cd-save.files.json` as committed, gave the same
table (`compare.py --table`). Each picture hash and answers hash is
XXH3-128.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20 | 22916350 | 13121 | none | `29ed03504d8d2cca2eee045d7ea790d7` | 0 |
| controls+2820 | 3000000050 | 26046645 | `52d8067ad4311304799924e64109e0a4` | `b35071d368cea81e8be8368b505a2951` | 122 |
| controls+14820 | 15000000050 | 143605782 | `f0f885161329308b65bbc040c103de24` | `9bdd4eea2e1c8ba1977253f8d7dc9a1c` | 170 |
| controls+21820 | 22000000050 | 200207792 | `f180ae26f8f72c149b60b368a80b5d4e` | `ee758acef41d1c0d416826a5f02f6944` | 910 |
| controls+39820 | 40000000050 | 343974705 | `43559053a4051441be0af3197bb19f44` | `94162efef52437f0442b6471ef93332d` | 2834 |
| controls+49820 | 50000000050 | 440574699 | `ea8fe5c28f2127bf8ea0ca3102cdc574` | `ca693d31171cfbd7d56303dc782fc3fd` | 1353 |
| controls+59820 | 60000000050 | 540230686 | `ea14fc77959108d635720e94caa4ddaa` | `c983cf43d037252dbe0ba7db0dda71a7` | 2773 |
| controls+67820 | 68000000050 | 619773775 | `64efba444ec0c3dcfb8ca4304434a31d` | `ca693d31171cfbd7d56303dc782fc3fd` | 3090 |
| controls+87820 | 88000000050 | 818531082 | `7d6492661b6a7cdf608d8a37e434d673` | `ca693d31171cfbd7d56303dc782fc3fd` | 0 |
| controls+95820 | 96000000050 | 897933418 | `36ed6f1d249cf6c6d7d91f5edbfd0c57` | `ca693d31171cfbd7d56303dc782fc3fd` | 0 |
| controls+104820 | 105000000050 | 970246187 | `d611316887d68dd8b8b38af88e7cb260` | `ca693d31171cfbd7d56303dc782fc3fd` | 0 |
| controls+107820 | 108000000050 | 1000230644 | `9d57dda0befbcdf0ea008e935e581563` | `ca693d31171cfbd7d56303dc782fc3fd` | 0 |
| controls+119820 | 120000000050 | 1098431525 | `c3299ddf65b6d0dffa7c26080cc6e534` | `ca693d31171cfbd7d56303dc782fc3fd` | 0 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| graphics | wait_text | 40000150 | 93450 | 10 |
| sound | wait_text | 110000150 | 101441 | 0 |
| controls | wait_text | 180000150 | 102541 | 0 |
