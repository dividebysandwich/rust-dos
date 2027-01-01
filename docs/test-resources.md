# Test resources

How to keep what makes a check repeatable: where the files go, what is
never committed, and how scenes of games are run. Read it before adding
or changing a scene, its runner, a probe, a list of scenes, another file
of evidence or a screenshot in the documentation. The short rules that
always apply are in AGENTS.md ("Test resources").

## Where a check's files go

Commit them in the pull request whose evidence uses them:

- A test that can use a small program of our own goes in `tests/`, and
  needs no fixture. A probe whose results a test checks goes there too,
  with its results, as `tests/win32/data/win98-dib-colors.c` does.
- A scene of a shareware or freeware DOS game that the game suite can
  download goes in the suite, if the suite covers the hardware it needs
  ([game-suite.md](game-suite.md)): it has no 3D cards, for example.
- Any other scene of a game or program goes in `fixtures/<program>/`
  (lower case, with hyphens, such as `fixtures/myth-3/`). A probe that
  no test checks and that belongs to no program goes in
  `fixtures/probe-<name>/`.

The older scenes in [regression-programs.md](regression-programs.md) are
outside the repository. A check can use one where it is. A new plan, or
a changed one, goes in `fixtures/`.

A program's folder holds:

- `README.md`: the program's release and patches, and for each scene the
  version it runs ("unknown" if it can't be confirmed), how to set it
  up, what it reaches, its settings and limits, and the results to
  expect (frame hashes, instruction counts, counters) with the commit
  of the build that gave them.
- `files.json`: the XXH3-128 of each file that a scene depends on. The
  installed ones are given by their path in the installed program: the
  program the scene starts, the programs that one starts (the game
  behind a launcher, for example), the libraries that change how it
  draws or plays, and any other file that tells the release from
  others. Disc images, ROMs and sound fonts are given by the runner's
  argument for them. Where that is a folder, each file used in it is
  given too. For a CUE sheet, a BlindWrite descriptor or an Alcohol 120%
  descriptor (`.mds`), list each file it names. For a CUE sheet also list
  any companion `<stem> (Track 0).bin` or `<stem> (Track 00).bin` pregap
  file and `<stem>.pregap.json` beside it, for BlindWrite also list its
  `.bwa` if one is present, and for Alcohol 120% each subchannel file
  (`.sub` or `.subcode`) beside it that the emulator looks for. A
  downloaded Glide overlay is given by its name in the emulator's own
  folder ("The runner", below). A scene that takes other arguments than
  the program's other scenes, such as an installed copy where they start
  from an empty folder, has a list of its own, `<scene>.files.json`,
  which the runner reads in place of `files.json`.
- `<setup>.conf`: our rust-dos configuration, which names no host folder or
  file. It sets `keyboard_layout` (to `us`, for example), because `auto`
  takes the host keyboard's, and typed text depends on it. Its `[autoexec]`
  starts with `CLS`, because the box above the first prompt shows the
  configuration's path on the host. The plan takes no picture before that.
  Each `[autoexec]` line takes emulated time, `CLS` included, so adding or
  removing one can change a scene's later results. Compare results only
  between runs with the same `[autoexec]`, and after a change to it, make
  the expected results again. A scene on the built-in Windows sets
  `windows_resolution` to the size it was recorded at, since the default can
  change: those recorded while the desktop started at 640x480 (98 and 98 SE
  before #4081, 95 until after 1.10.2) set `640x480`. A configuration for
  a game that has a game fix (`src/game_fixes.rs`) lists the fixes the
  scene takes in `[emulator]` (`game_fixes=name,name`, or
  `game_fixes=none`), so that a new fix for the game changes its results
  only once someone adds the fix to the list. The run then stops at an
  unknown name, and the log has a line for a listed fix whose program
  starts without being the file the fix is for.
- `<scene>.plan.json`: the input from power-on, for a `--deterministic` run
  with a fixed `--cycles` and `--start-time`. Its stops are at fixed
  emulated times, at breakpoints, or a time after a wait for the machine
  ("Waits in a plan", below). It neither loads nor saves a state: the
  runner's cache does that ("Save states", below). Each of its setups
  has its own list of the answers to compare (`answers`), with the
  counters of its own card, because `compare.py` counts a value that
  isn't there as a difference. A setup with `audio_peak` also saves, at each
  stop, the loudest sample since the stop before, or at the first stop,
  since the startup pause. That shows whether there was sound, and no more:
  equal peaks don't show that the sound is the same. `run.py` reads it with
  `/api/status?reset_peak=true` at the end of each pause, so plain reads of
  the status by anything else don't change it. A build from before
  `reset_peak` sets the peak back to 0 at every status read, and `run.py`'s
  help says what that does to its peaks; `compare.py` names such a run.

  A new plan sets `"click_settle_ms": 50`. A click or a press that moves
  the pointer then leaves it there for 50 ms before the button goes
  down, as a real mouse rests over a button before it clicks: some
  programs act on a button only once they have seen the pointer over it.
  Without the field the runner presses in the frame of the move, which
  the plans written before the field were recorded with, so their
  results stay as their READMEs give them.
- The source of a probe program, and the patch of a build made only for
  a check (a counter, for example), with what it is for and the commit
  it applies to. Make the patch with `git diff`: `git format-patch` adds
  its author's name and email address. Such a build isn't the one whose
  behaviour or speed is claimed, unless the description says so.

No build reads the folders in `fixtures/`, and the only files in them that a
test reads are `glquake/prep.py` and `probe-quoted-names`'s log and
`files.bat`. So CI doesn't run the Rust workflow for a pull request that
changes only the other files there and documentation. It does run it for a
change to those files or to the tools in `fixtures/` itself. A file in a
program's folder that a test reads needs a line in the workflow's `paths`
too. `.gitattributes` turns off line-ending conversion in `fixtures/`, since
the emulated machine can read those files. Use LF, and CRLF only where a
program in the emulated machine needs it.

## A scene plays as a user would

A plan types, clicks and picks what a user of the program would. When
recording or reviewing one runs into an emulator bug that a user would
see (a dialog that refuses a name Windows takes, a menu that doesn't
open, a crash), the bug is fixed at once, and the plan keeps the user's
way through it:

- Don't steer the plan around the bug: no full file name where a user
  types the short one, no other menu path, no other setting or
  configuration, no wait that hides a hang.
- Fix it in the pull request at hand when it is in the code that one
  changes. Otherwise open an issue with the game's name and a
  high-priority label, and start its fix now, ahead of other queued
  work. The plan that showed it is the fix's game check: it fails on
  main and passes on the branch.
- Until the fix is merged, a scene that needs it says so in its README,
  and a run of it on main shows the bug.

A review that finds a plan steering around a bug reports it as a
finding, and the fix follows these steps.

## What is never committed

Only what we wrote is committed, with hashes and counts, and the results
of our own probes. This covers test resources and evidence, wherever in
the repository they go, but not the emulator's own data, such as its
fonts. Files committed before these rules are no example to follow: a
maintainer decides whether they stay.

A probe's results are the values that it got from the real system and
the pixels that it drew itself, without copies of the system's files,
fonts, icons or memory. For programs that aren't ours, never commit any
of these, changed or not:

- program files, parts of them or disassembly of them, disc and disk
  images, BIOS and sound ROMs, and files of Windows or of a driver;
- save states, memory dumps and overlays. A state holds the emulated
  memory, with the program's code and data in it, and an overlay holds
  files the program wrote;
- screenshots, sound, video, and logs, captures or traces that hold
  textures, vertices, text or other data of the program (hashes and
  counts of them are fine). Screenshots that illustrate the
  documentation are an exception ("Screenshots in the documentation",
  below);
- a configuration, registry or saved-game file that the program wrote.
  Set the options with the plan's input or with settings we write, and
  list them in the README.

In any file, the keys that a plan types and a patch included, never
commit:

- serial numbers, CD keys, the answers to a copy protection's
  questions, tokens, or hashes of them. Typing them in the emulated
  machine for a test needs no approval (`AGENTS.md`), but do a setup
  step that asks for one before the plan, in the installed program, or
  keep a plan that types one local;
- people's names, email addresses, account names and host names, except
  in the text of a license that has to be included (below). Where a
  program asks for a player's name, the plan types a made-up one;
- absolute paths and drive letters of the host. Paths inside the
  emulated machine, such as `C:\SOF2`, are fine;
- anything derived from a copy protection's checks.

A file that isn't ours can be committed when its license allows
redistribution from a public repository. The license permits only the
files it covers: a state or a picture also holds what other programs put
in it. Put the license's name and source in the README, and its text
next to the files if it asks for that. If it isn't clear that a file may
be committed, leave it out and ask a maintainer.

Builds aren't committed. The description gives the commit, the patch,
the build command and the XXH3-128 of the program that was run, so
that the same source can be built again. The new build's hash may
differ.

## Screenshots in the documentation

A few small screenshots of a game or another program that isn't ours
may go in the documentation, where a picture shows what a documented
feature or setting of rust-dos does better than words, such as two
settings side by side. We rely on fair use for them, so they stay few
and small, and each one illustrates the text. The program's files,
assets, scripts and disassembly stay out, as above. Such a screenshot:

- is approved by a maintainer, who chooses or accepts the picture;
- goes in `docs/evidence/<topic>/`, as a JPEG that holds only the
  picture: no EXIF, XMP or comment data (ffmpeg, for one, writes its
  own name in a comment);
- is cropped to the part that makes the point, and scaled down only
  where what it shows stays visible: scaling and JPEG's chroma
  subsampling blur single pixels and dither patterns;
- shows nothing that the list above keeps out of every file: no key, no
  person's name and no host path, such as the one in the box above the
  first DOS prompt;
- is linked from the page it illustrates, with a caption that names the
  program and says what the picture shows.

The pictures in `docs/evidence/xbrz/` are older than this rule and don't
meet it: no page links them, none has a caption, and each is 2560 pixels
wide with the encoder's name in a comment. They are no example to
follow, and a maintainer decides whether they stay.

A check's evidence in the repository holds no screenshots, in
`docs/evidence/` or anywhere else: a scene's pictures are compared and
kept as hashes.

## Hashes

These hashes tell one file from another, and are written as 32 lower
case hex digits. XXH3-128 is much faster than SHA-256 or SHA-1, though
reading a file that isn't cached can take longer than hashing it. The
runner takes it from Python's `xxhash` package (`xxh3_128`), reads
files in parts, and stops if the package is missing. Install it with
`python -m pip install xxhash`.

XXH3 gives no protection against a file that someone changed on
purpose. A download that has to be trusted, a program approved as
outside code, and anything used to sign in keep SHA-256. The emulator's
own hashes stay as they are too: SHA-256 in its save states' checks and
for the Sound Canvas's ROMs, SHA-1 where munt checks an MT-32's, and MD5
for the almanac. A README gives each hash the name of its algorithm
where it isn't XXH3-128.

## Save states

**Metadata of individual states isn't committed.** No committed file
or commit message gives a state's name, size, hash, build, path or
storage location, or those of the files saved with it. Keep them in
notes outside the repository. A pull request, an issue or a comment
can name a state and say how it was used, when that supports what it
says. States are never attached or published, because they hold the
program's code and data. Evidence from a run that started from a state
gives the scene, its settings and the builds that were compared, and
says that each build started from a saved scene.

**A state made from a plan is a local cache, and the plan is the
source.** A state only saves time, and the scene can be reached without
it. A scene goes in `fixtures/` only with a plan that reaches it without
a state. Until there is one, describe the place in the program and say
that it has no plan yet.

The runner's cache works like this (`--state-at`, `--state-cache` and
`--no-state-cache` in `python fixtures/run.py --help`):

- **Made when needed:** where the caller gives a cache folder and the
  stop to save at, the runner looks for the state it needs. The folder
  is `--state-cache`, or the environment variable
  `RUST_DOS_STATE_CACHE` when that option isn't given, and the stop is
  `--state-at`. If there's no state that it can use, it plays the plan
  from power-on, saves the state, and keeps it for later runs on that
  machine. Without a cache folder or a stop, or with
  `--no-state-cache`, it plays the plan.
- **Saved at a stop of the plan:** the save is at one of the plan's stops,
  timed (`ms`) or after a wait (`after`), which every run of the plan
  makes, from power-on or from a state. Deterministic mode guarantees the
  same run only with the same stops. Both kinds qualify because the
  emulator pauses for either at the boundary of an emulated millisecond,
  the same pause point. `--state-at` names the stop by its number, counted
  from 0 as `result.json` and `compare.py` count them. A plan that gains
  or loses a stop gets new states, since the plan's hash is in the key. It
  can't be the last stop, because the check of a new state (below) needs a
  later one, which can be of any kind. A breakpoint's stop (`break`) isn't
  a save point yet: a breakpoint stops the machine within a millisecond,
  and no test shows that a save and load there give the run from power-on.
  Every input sent before the stop has to be delivered there and every
  wait met, or no state is made. A run from the state keeps what the stop
  counts from: for a stop after a wait, the wait's time and the stop's
  `after` and `target_ms`, from the record of the run that made the state.
  The save comes before the plan sends that stop's input, which a run from
  the state then sends. No input is queued there, and no key is held down:
  an emulator that loads the state ignores the release of a key it didn't
  press itself, so the key would stay down. The runner refuses a stop
  where the input before it leaves a key, a mouse button or a pad input
  down. The save uses `"strict_match"` and `"check_files"`, and the runner
  copies the writable drives while the machine is still paused there.
- **When one is reused:** only when all of these are the same as when the
  state was made: the emulator's program and the libraries it loads, the
  settings of the deterministic run that makes the state (its command
  line, and the environment variables that can change the run, such as
  `RUST_DOS_*` and `SDL_*`), the plan, the committed configuration, the
  runner, the hashes of every other input, the stop of the save and its
  emulated time, and, where OpenGL draws, the GPU and its driver. It also
  needs its unchanged copy of each writable drive as it was at the save.
  What every run has of its own doesn't count: its folders, log and port,
  and the run lock's variables. Folder drives are compared by what they
  hold. Disc images are compared by their paths too, because a load mounts
  them from the paths in the state, and so are the ROMs' folders, which a
  strict-match load compares. If anything differs, the runner makes a new
  state beside the old one. If a state that fits is refused at the load,
  or the host can't be checked, the runner plays the plan from power-on
  and makes none. It never overwrites or deletes a state. Loading without
  an error doesn't show that a state fits.
- **Each build has its own:** a check that compares main with a branch
  never loads one build's state in the other. A state made by main can
  hold main's version of what the branch changes.
- **Checked before it's kept:** the runner loads a new state in a fresh
  emulator and plays on to a later time that the plan also reached, once
  deterministically. The instruction count, the emulated time and the
  picture have to be the plan's. Only then does the state go in the
  cache, in one step, together with its drives' copies and the record of
  what it was made from. A failed or interrupted run leaves nothing that
  a later run could use, and the runner can delete its own unfinished
  files. Two runs that make the same state don't mix their files.
- **Never changed by a run:** each run mounts its own copy of the
  writable drives. The load's `"folders"`
  ([llm-debugging.md](llm-debugging.md), "Loading a state in another
  run") names the folder of every plain folder drive, the read-only ones
  included. Otherwise, a plain load mounts the folder that the state
  names. No program runs before the load, because it could change the
  copies. Outside deterministic mode the machine starts at once, so the
  copy of the configuration for a run that loads a state there leaves
  out `[autoexec]`. That doesn't stop C:'s `AUTOEXEC.BAT` or a `-boot`
  image, so a run outside deterministic mode doesn't load a state of a
  scene that has either. Each copy of a drive keeps the files'
  modification times and read-only attributes: programs can read them,
  and `"check_files"` doesn't compare them. A drive mounted with
  `-overlay` keeps its folder below as the copy, and the state keeps the
  overlay's files beside it (`a.C.overlay`, "Overlays" in
  llm-debugging.md): the load's `"overlays"` names a new folder of the
  run's for it, and the cache keeps the copy with the state. A writable
  drive mounted from a disk image can't be cached this way. Where the
  runner can't copy or check a writable drive, it plays the plan.
- **Loaded with the checks on:** each load uses `"check_files"`, and in a
  deterministic run `"strict_match"` too. If the load is refused, or its
  reply has `unchecked`, or its `"debugger_reset"` says it cleared
  anything (breakpoints, queued input, held keys, a stop under way: a run
  loads at the startup pause, before it sets any), the runner doesn't use
  the state, and starts again with new copies of the installed files.
  "Checks that can't be deterministic", below, has the load for those
  runs.
- **Private:** the cache folder is outside the repository, the work
  folder and the arguments' folders, and is always given by the caller,
  by the option or the environment variable. No committed file names
  one. Nothing from it is committed or published.

A run's `result.json` says how it started: `same.start` is `power-on`, or
the number of the stop of the state it loaded (`{"state_at": N}`). `cache`
says whether the run used or made a state, and why it didn't. `compare.py`
compares only runs that started in the same way. It doesn't compare a run
with a cache and one without either, even when both played from power-on:
the first gives the ROMs that no argument names the cache's empty
`no-roms` folder, so their `run.conf` differs. A run from a state has only
the stops from the save on, and takes the inputs and waits before the save
from the record of the run that made it. Its first stop's audio peak is 0,
since no sound has played since the load.

A check whose claim needs a run from power-on doesn't use a cached
state. Logs, traces and the counters that a state doesn't hold, such as
`dynrec`'s, start with the emulator and not with the plan. After a load
they leave out what came before it. Compare them only between runs that
start in the same way, and with the README's only from power-on.

**Deleting them:** a state in the cache that its plan can make again can
be deleted without asking, when no run is using it. Check the plan, the
program's files and the build that made it: if one of them is gone, or
it isn't clear whether the plan still reaches the scene, ask first. A
state that didn't come from the runner's cache, such as one saved during
play or with an older runner, isn't a cache. Record a plan for its scene
or keep the state, and always ask its owner before it's deleted. Ask
through the maintainer you work for, or the coordinator if you have one.

## The runner

One runner, `fixtures/run.py`, plays the plans of every program, and
`fixtures/compare.py` compares two of its runs or prints one run's
results for a README. `python fixtures/run.py --help` describes the
plans, `files.json`, the arguments and what isn't checked, and
`python fixtures/test_tools.py` tests both tools and `glquake/prep.py`.
The runner only does deterministic runs. It doesn't do other runs yet.
It has the cache of states ("Save states"), and no argument for a state
from elsewhere. When a plan needs something it doesn't have, extend it, and
keep the older plans playing as they did. When two pull requests change
it, the second to land merges main in and keeps one runner that plays
the plans of both. A program's folder gets a script of its own only for
a step that fits no plan.

The runner has to:

- take the emulator, the installed program, the output folder and every
  other file that isn't committed as arguments or environment variables,
  with no default path, and stop and name one that is missing;
- check the files against `files.json` before the run, and stop if they
  differ;
- write a copy of the configuration into the output folder, with the
  drives (`[drives]`) and other files of its arguments added, and start
  the emulator with `--config` and that copy, in the output folder.
  Without `--config` the emulator reads the user's own configuration,
  and without a C: it mounts the current directory as C:. Screenshots
  and recordings go in `capture` in the current directory unless
  `capture_dir` names another folder;
- start the emulator with `--mute`. The host's sound device then plays
  silence at its usual rate, while the audio peak, `/ws/audio` and the
  recordings get the sound as they would without it;
- account for the files that the emulator finds by itself, even with
  `--config`. Its own folder is the program's folder if that holds a
  `rust-dos.conf`, and otherwise the per-user folder. Without
  `mt32roms`, `sc55roms` or `awe32rom`, it looks for those ROMs in its
  own folder and other usual places. On a machine with a Voodoo Graphics
  or a Voodoo2, Z:'s `GLIDE2X.OVL` is the one downloaded to its own
  folder, if there is one. For a Voodoo2, that file is called
  `GLIDE2X-VOODOO2.OVL` there. For a scene with such hardware, the runner
  sets the ROMs' paths from its arguments, or to an empty folder if the
  scene was recorded without them. It checks the downloaded overlay
  against `files.json`, or that there is none if the scene was recorded
  without it. It doesn't give the emulator another per-user folder,
  because the run lock is there by default, wherever its own folder is;
- keep the user's own prompt and keyboard out of the run, since
  `--deterministic` doesn't. The prompt suggests lines from
  `shell_history.txt` in the emulator's own folder, and adds each line
  typed to it, so the copy of the configuration sets
  `save_history=false` in `[shell]`. Unless the machine boots a disk, it
  takes the host's Caps Lock and Num Lock: when it starts, when its
  window gets the focus, and when the settings window closes. In a
  deterministic run, the runner turns them off at the startup pause
  (bits 6 and 5 of the byte at `phys:417`, with `PUT /api/memory`: in
  protected mode, the server takes 0040 in 0040:0017 for a selector).
  That pause isn't at emulated time 0, so the runner saves its time, and
  two runs that are compared need the same one. It's unknown whether
  the emulator's code reads the byte before it's cleared. Nobody gives
  that run's window the focus or opens its settings window. A plan
  presses each of the two keys an even number of times, as a plain key
  event, so both are off again at its end. The runner reads the byte
  again there: if either bit is set, the run doesn't count. The byte
  can still have changed after the clear and changed back by the end.
  Other runs have no startup pause, so their result says that the
  host's locks could be on;
- set `RUST_DOS_VOODOO_THREADS=0` in a deterministic run and save what
  it set. The Voodoo cards' software renderer then starts no workers
  and draws each job as it's submitted. With workers, in builds without
  the fix of
  [#2428](https://github.com/dividebysandwich/rust-dos/issues/2428), a
  Banshee's or Voodoo3's triangle can read a texture that others are
  still drawing to, so a picture could depend on the host's threads. The
  emulator doesn't report its workers, so the records show what was set
  and don't confirm it. This prevents only differences that come from
  those workers. It doesn't show that the rest of a run always repeats,
  and does nothing for OpenGL. These runs can't catch a bug in how the
  workers share the drawing, so a change to the workers needs tests of
  its own. For runs of such a change, `--voodoo-workers default` leaves
  the variable out, whatever the runner's own environment has, and the
  records have null for it. The emulator then chooses its usual number
  of workers, which depends on the host and can be none. `compare.py`
  says what each run used. It refuses runs with different values, runs
  with a value other than 0 and null, and a run whose record doesn't
  have one. Its `--workers-differ` compares a run with 0 and one with
  the default of the same program, and lets nothing else differ. Two
  runs with the default can have used different numbers of workers;
- fix the fonts outside deterministic mode, where `windows_fonts=auto` also
  reads the host's. There, the copy sets `liberation`, or the folder of
  the fonts that the scene uses, which is an argument;
- take a plan's paths as relative: what it reads to the plan's folder,
  what it writes to the output folder, and make them absolute before it
  sends them to the debug server;
- only read the installed program and its disc images. Each run mounts
  its own writable copy, or the original with `-overlay` and a folder in
  the output folder. Without `-overlay`, a hard disk image gets its
  delta file next to the original, and what the machine writes to a
  floppy image goes into the image itself. A run writes nothing in the
  checkout;
- take a free port and its own log, and stop the emulator it started by
  its process ID (AGENTS.md, "Several agents on one machine");
- load or save a state only in its cache, or at a path given in an
  optional argument, and record nothing about one in a committed file;
- work on Windows, Linux and macOS. A README says what works on only one
  of them.

## The release plans

Most plans have no wait for a picture, so they play to their end on a
black screen too. `run.py` then says "played, nothing checked", and only a
look at the pictures, or a comparison, shows what the program did.
`fixtures/release_plans.py` makes that comparison for the plans in
`fixtures/release-plans.json`, before a release:

    git worktree add ../last-release v1.11.0
    python fixtures/release_plans.py --old LAST_RELEASE \
        --old-fixtures ../last-release/fixtures --new BUILD \
        --args FILE --work DIR

Each build plays the plans of its own version, since many wait for the
exact picture that their version draws. A plan fails when the new run
doesn't reach its end, is silent up to a stop where the old one isn't, or
shows a single color where the old one doesn't. Every other difference
makes it a "LOOK", with the pictures on `DIR/report.html` for somebody to
look at. The page says where no sound was compared, which takes setups
that save `audio_peak`. `--core` plays only the plans that the list marks
so, about 20 minutes for one build. `--help` has the rest, and the form of
FILE, which has this computer's paths.

A plan on the list is there for what it covers, which its line says: a
graphics card, a kind of film or sound, an installer. Add one when a
release broke something that none of them reaches.

## Waits in a plan

A plan's input can wait for an event in the machine instead of being
sent at a fixed time: an address reached (`wait_address`), text on the
screen (`wait_text`), a change of the video mode or the picture's size
(`wait_mode`), a picture (`wait_frame`), or the program asking for the
keyboard or the mouse (`wait_poll`). [llm-debugging.md](llm-debugging.md)
("Scripts that wait for the machine") describes each one and how to
learn the values to wait on. In a plan, each wait has a `label` that is
a name and that no other wait of the plan has. The events after a wait
in the same input go in once it is met:

```json
{"ms": 36000, "input": [
  {"type": "key", "key": "esc"},
  {"type": "wait_mode", "width": 800, "height": 600, "label": "menu",
   "timeout_ms": 20000}]}
```

A stop can come a fixed time after a wait, in place of `ms` or `break`.
Its `ms` (0 or more) counts from the start of the emulated millisecond
in which the wait was met, and `limit_ms` is the emulated time by which
the stop has to come. The wait is in an earlier stop's input:

```json
{"after": {"wait": "menu", "ms": 5500, "limit_ms": 60000},
 "shot": "menu",
 "input": [{"type": "mouse", "action": "click", "x": 240, "y": 230}]}
```

The emulator pauses there itself (`until_wait` in llm-debugging.md), so
the stop is the one that `"ms"` at the same time would make, and the run
is the same. The result saves the time and instruction count of each
wait, and of each stop after one. A wait that times out ends the run as
incomplete, with the emulator's error, which names the wait.

Prefer waits:

- **For input that the program has to be ready for:** a click on a menu
  that appears after a load, a key at a prompt, or anything after a film
  or a disc read. Sent at a fixed time, such input lands somewhere else
  once a build loads faster or slower, and the scene then shows another
  screen. Wait for what a person would wait for, and send the input a
  short time after it.
- **For comparing builds that change the timing:** a change to the CPU's
  speed, the disc or the pacing of `cycles` moves every fixed-time stop
  to another moment of the program. A stop after a wait is at the same
  moment of the program in both builds, as far as the program's own
  timing goes on in the same way after the wait. `compare.py` compares
  such a stop by its time and instruction count since its wait, and
  reports when each run met each wait: the difference is how far the
  change moved the program up to that point.

Fixed times stay fine only for input that the program takes at any
time, as a film that a key skips does. A program whose timing today's
builds don't change still gets waits: a later merge can move it, and
the plan then breaks. A wait has to be something the program shows or
does every time at that point: a picture that animates, or a cursor
that blinks, can miss the 10 ms points at which the waits are checked.
A `wait_frame` hash includes the game's own cursor where the game draws
it.

### Writing a plan that lasts

A plan is replayed by later builds, which load faster or slower and
draw with other code. Write it so that a change in timing moves its
stops with the program instead of breaking it:

- **Fixed times only at the start.** The first stop can come at a fixed
  time after power-on. Every later input that the program has to be
  ready for goes after a wait, and every later stop is an `after` stop
  that counts from a wait, with a `limit_ms`.
- **Start each wait in the input of the step before it.** A wait starts
  looking when its input is sent. One started at a later fixed stop
  misses an event that came before that stop. The NBA Live 2000 plan
  broke that way when a merge brought its title forward.
- **Wait for a screen that stays.** Wait for the menu that a player
  clicks on, which stays until they click, and not for a title or a
  logo that shows for a moment and goes by itself.
- **Wait for the screen you then act on.** Before a click at fixed
  coordinates, wait for the picture or the text that shows the thing
  clicked, so the click can't land on another screen.
- **Generous timeouts.** Give each wait and each `limit_ms` about three
  times the emulated time the step took on the build that recorded it,
  so that a slower build still meets it. A wait that never comes still
  fails, with the wait's name, so a hang still shows.
- **Replay on two builds before the push.** Play the plan on the build
  that recorded it and on another build of main, where one is kept,
  that is some merges away. Both have to meet every wait.

A committed plan that stops working later is how a regression shows.
Fix it at once: find why it fails on main, fix the emulator if main
broke the program, or the plan if it relied on wrong behaviour, and
tell the coordinator or maintainer. Never skip a broken plan, or swap
it for another program in a check, because it stopped working.

**Input from real play:** `--record-input FILE` (llm-debugging.md,
"Scripts from files, and recording the window's input") writes the
keyboard and mouse input given in the window, with `wait` events between
them. Recorded in a `--deterministic` run with the plan's `--cycles`,
`--start-time` and configuration, from power-on, it plays back as the
same run when the plan sends it as the input of a stop at 1 ms, as
`fixtures/doom/waits.plan.json` does with its script. The recording
doesn't have game controllers, the mouse's wheel or the VR headset's
input, and doesn't replay across a state load or a rewind, since the
script has no load. Keys are recorded as scan codes, which a plan takes:
the runner counts Caps Lock (3Ah) and Num Lock (45h) going down. Then
replace each `wait` that stood for the program getting ready with a
wait for what the player waited for, so that the input keeps working
when the timing changes.

## Programs on more than one disc

A CD-ROM drive (`"how": "read-only"`, `"options": "cdrom"`) can take a
list of the runner's arguments, each a supported CD image, in place
of one: the discs in order. The first is in the drive from power-on,
and a `swap` event in a stop's input puts the next one in, as Ctrl+F4
does for a player. `"drive"` limits it to one drive with a list. After
the last disc comes the first again. Such a drive takes no `-label`,
which would give every disc the same label, and a swap in a plan with
no list to swap is refused. `files.json` lists each disc under its own
argument:

```json
"drives": {"D": {"arg": ["disc1", "disc2", "disc3"], "how": "read-only",
                 "options": "cdrom"}}
```

```json
{"ms": 90000, "input": [
  {"type": "wait_frame", "hash": "HASH OF THE DISC 2 DIALOG",
   "label": "disc2", "timeout_ms": 600000},
  {"type": "swap", "drive": "D"},
  {"type": "wait", "ms": 1000},
  {"type": "key", "key": "enter"}]}
```

The swap goes in at an input point, as a key does, so a run that swaps
repeats. Wait for the setup's request for the disc before the swap,
with a `wait_frame` of its dialog (or a `wait_text` on a text screen),
as a player waits for it: a setup that reads the drive before it asks
would read the next disc too early. The `images_swapped` journal entry
gives each swap's messages. A `--record-input` recording doesn't have
Ctrl+F4: add the `swap` events to the plan by hand.

## Checks that can't be deterministic

These checks ("Deterministic comparisons" in
[comparing-builds.md](comparing-builds.md)) start, where they can, from
a state that the plan's deterministic run saved on the same build. Use
a plain load, since a strict match refuses a state saved with
`--deterministic`. It takes `"folders"` and `"check_files"` as well. A
plain load goes through whatever differs, so check each entry in its
`differences`. Stop at one that isn't expected, and if the reply has
`unchecked`. Where a check can't start from a state, the README gives
the point of the program at which each input is sent. In place of
hashes, it says what has to hold, such as the renderer and a counter's
range.

## A README's results

They belong to its commit. A later build may give others, so a check
compares main with the branch, and doesn't hold either to the README.
When a check finds that main's results have changed, its pull request
puts the new ones in the README, with main's commit. When the branch
changes them on purpose, it puts the branch's there, with the branch's
commit, and the description says why they are right. A plan that a check
finds no longer reaches its scene is recorded again in that pull
request.

## Before each push or post

Before each push that adds or changes test resources, evidence, a list
of scenes such as [regression-programs.md](regression-programs.md) or a
screenshot in the documentation, the draft's first one included, check
every commit it adds. Git keeps a committed file in its history even
after a later commit deletes it, and the branch's final diff doesn't
show such a file. `git log -c --name-status origin/main..HEAD` lists
each commit's message and files, and `-p` in place of `--name-status`
shows the files' text. It doesn't show what a binary file holds: open
each one, and check that a screenshot for the documentation holds only
the picture (above). Read all of it, for the things above and for
absolute paths, inside JSON strings too. Read a description, an issue or
a comment about any of them in the same way before you post it or an
edit of it, since GitHub keeps the earlier versions. The emulator's log
(its `[STATE]` lines, for example), the journal and the replies to a
save or a load give the host's paths: take them out of what you quote.
In a committed file or a commit message, also take out states' names.
Pictures of the DOS prompt can show host paths too, in the box above the
first prompt and in `MOUNT`'s list: don't post one that does.

`.gitignore` keeps the usual output of a run out of `fixtures/`, but it
knows files only by their names. It also ignores a probe's results that
have such a name, `results.log` for example, so use another, such as
`results.txt`, and check that the commit has each file. If a commit
holds something that can't be committed, remake the unpushed commits so
that none of them holds it. If it's already pushed or posted, tell the
maintainer you work for at once, through the coordinator if you have
one, without a public comment or description that points to it. The
maintainer decides how it is removed.

## Before the pull request is marked ready

For a pull request that adds or changes a scene or the runner:

- Run each scene it adds or changes from a fresh checkout of the pushed
  head in another folder, with another output folder, on a build of the
  README's commit, **from power-on without the cache**. Check that the
  results are the ones the README gives. A run of the files in the work
  folder doesn't show this.
- After a change to the runner, also play the committed plans that use
  the changed part, where their programs are on the machine. Name the
  ones you couldn't play in the description.
- Name the fixture and what its arguments stand for in the evidence
  (the build's commit, the release), without the paths of your machine.

Before a work folder is deleted, check that each scene used as evidence
can be made again from what is committed. If it can't, commit what is
missing first, or keep the folder. Where a kept file is goes in private
notes. "Save states", above, says which states can be deleted.
