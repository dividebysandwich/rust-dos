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
  run copies and mounts as C:.
- **What it runs:** `CIV.EXE` from D:, from `[autoexec]`. It waits for
  each of the three text-mode prompts and answers 3 (EGA), 5 (Roland
  MT-32) and 1 (mouse and keyboard). Every later stop comes a fixed
  time after the third prompt (`controls`): E in the credits for EARTH,
  Space twice to end the opening, Chieftain, 7 civilizations, the
  Romans, Caesar, the notes, B to found Rome, one turn, then Save Game
  on D:. The game can't make `CIVIL0.MAP` there (`Create File ... Error=05`
  in the log), shows "Error writing map file." and "Game NOT saved.",
  and goes on. Save Game on C: then writes `CIVIL0.SVE` and `CIVIL0.MAP`
  and shows "Game has been saved." at the last stop, 120 s after the
  prompt.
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
