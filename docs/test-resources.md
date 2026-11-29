# Test resources

How to keep what makes a check repeatable: where the files go, what is
never committed, and how scenes of games are run. Read it before adding
or changing a scene, its runner, a probe or a list of scenes. The short
rules that always apply are in AGENTS.md ("Test resources").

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

- `README.md`: the program's release and patches, how to set it up, what
  each scene reaches, its settings and limits, and the results to expect
  (frame hashes, instruction counts, counters) with the commit of the
  build that gave them.
- `files.json`: the SHA-256 of the installed files that tell the release
  from others, by their path in the installed program, and of the disc
  images, ROMs and sound fonts each scene needs, by the runner's
  argument for them.
- `<setup>.conf`: our rust-dos configuration, which names no host folder
  or file.
- `<scene>.plan.json`: the input from power-on, at fixed emulated times,
  for a `--deterministic` run with a fixed `--cycles` and `--start-time`.
  It neither loads nor saves a state.
- The source of a probe program, and the patch of a build made only for
  a check (a counter, for example), with what it is for and the commit
  it applies to. Make the patch with `git diff`: `git format-patch` adds
  its author's name and email address. Such a build isn't the one whose
  behaviour or speed is claimed, unless the description says so.

No build or test reads `fixtures/`, so CI doesn't run the Rust workflow
for a pull request that changes only fixtures and documentation.
`.gitattributes` turns off line-ending conversion there, since the
emulated machine can read those files. Use LF, and CRLF only where a
program in the emulated machine needs it.

## What is never committed

Only what we wrote is committed, with hashes and counts, and the results
of our own probes. This covers test resources and evidence, wherever in
the repository they go, but not the emulator's own data, such as its
fonts. Files committed before these rules, such as the pictures in
`docs/evidence/`, are no example to follow: a maintainer decides whether
they stay.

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
  counts of them are fine);
- a configuration, registry or saved-game file that the program wrote.
  Set the options with the plan's input or with settings we write, and
  list them in the README.

In any file, the keys that a plan types and a patch included, never
commit:

- serial numbers, CD keys, tokens, or hashes of them. Do a setup step
  that asks for one before the plan, in the installed program;
- people's names, email addresses, account names and host names. Where a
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
the build command and the SHA-256 of the program that was run, so that
the same source can be built again. The new build's hash may differ.

## Save states

**Nothing about an individual state is public.** No committed file,
commit message, pull request, issue or comment gives a state's name,
size, hash, build, path or storage location, or those of the files saved
with it. Keep them in private notes. Evidence from a run that started
from a state gives the scene, its settings and the builds that were
compared, and says that each build started from a saved scene.

**A state made from a plan is a local cache, and the plan is the
source.** A state only saves time, and the scene can be reached without
it. A scene goes in `fixtures/` only with a plan that reaches it without
a state. Until there is one, describe the place in the program and say
that it has no plan yet.

The runner works like this, once it has the cache:

- **Made when needed:** where the caller gives a cache folder, the
  runner looks for the state it needs. If there's none that it can use,
  it plays the plan from power-on, saves the state, and keeps it for
  later runs on that machine. Without a cache folder, it plays the plan.
- **When one is reused:** only when all of these are the same as when
  the state was made: the emulator's program and the libraries it loads,
  the emulator's settings (command line and environment included), the
  plan, the configuration, the runner, the hashes of every other input,
  and the emulated time of the save. Drives are compared by what they
  hold, since each run's folder differs. It also needs its unchanged
  copy of each writable drive as it was at the save. If anything differs
  or can't be checked, the runner makes a new state. Loading without an
  error doesn't show that a state fits.
- **Each build has its own:** a check that compares main with a branch
  never loads one build's state in the other. A state made by main can
  hold main's version of what the branch changes.
- **Checked before it's kept:** the runner loads a new state in a fresh
  emulator and plays on to a later time that the plan also reached, once
  deterministically. The instruction count, the emulated time and the
  picture have to be the plan's. Only then does the state go in the
  cache, in one step, together with its drives' copies and the record of
  what it was made from. A failed or interrupted run leaves nothing that
  a later run could use. Two runs that make the same state don't mix
  their files.
- **Never changed by a run:** each run loads the state onto its own copy
  of the drives, named in the load's `"folders"`
  ([llm-debugging.md](llm-debugging.md), "Loading a state in another
  run"). `"folders"` takes only plain folder drives, so a drive mounted
  with `-overlay` or from a hard disk image can't be cached this way.
  Where the runner can't copy or check a writable drive, it plays the
  plan.
- **Private:** the cache folder is outside the repository, and is always
  given by the caller. Nothing from it is committed or published.

A check whose claim needs a run from power-on doesn't use a cached
state. A cached state also doesn't replace a comparison with one that
each build made itself.

**Deleting them:** a state in the cache that its plan can make again can
be deleted without asking, when no run is using it. Check the plan, the
program's files and the build that made it: if one of them is gone, or
it isn't clear whether the plan still reaches the scene, ask first. A
state that didn't come from the runner's cache, such as one saved during
play, isn't a cache. Record a plan for its scene or keep the state, and
always ask its owner before it's deleted.

## The runner

One runner, `fixtures/run.py`, plays the plans of every program, and its
docstring describes the plans, `files.json` and its arguments. It
doesn't exist yet: the first pull request that needs it adds it. When a
plan needs something it doesn't have, extend it, and keep the older
plans playing as they did. When two pull requests add or change it, the
second to land merges main in and keeps one runner that plays the plans
of both. A program's folder gets a script of its own only for a step
that fits no plan.

The runner has to:

- take the emulator, the installed program, the output folder and every
  other file that isn't committed as arguments or environment variables,
  with no default path, and stop and name one that is missing;
- check the files against `files.json` before the run, and stop if they
  differ;
- write a copy of the configuration into the output folder, with the
  drives (`[drives]`) and other files of its arguments added, and start
  the emulator with `--config` and that copy. Without `--config` the
  emulator reads the user's own configuration, and without a C: it
  mounts the current directory as C:;
- take a plan's paths as relative: what it reads to the plan's folder,
  what it writes to the output folder, and make them absolute before it
  sends them to the debug server;
- only read the installed program and its disc images. Each run mounts
  its own writable copy, or the original with `-overlay` and a folder in
  the output folder. A hard disk image mounted without `-overlay` gets
  its delta file next to the original. A run writes nothing in the
  checkout;
- take a free port and its own log, and stop the emulator it started by
  its process ID (AGENTS.md, "Several agents on one machine");
- load or save a state only in its cache, or at a path given in an
  optional argument, and record nothing about one in a committed file;
- work on Windows, Linux and macOS. A README says what works on only one
  of them.

## Checks that can't be deterministic

These checks (the end of "Comparing what two builds draw" in AGENTS.md)
start, where they can, from a state that the plan's deterministic run
saved on the same build. Use a plain load, since a strict match refuses
a state saved with `--deterministic`. Check each entry in the load's
`differences`, and stop at one that isn't expected. Where a check can't
start from a state, the README gives the point of the program at which
each input is sent. In place of hashes, it says what has to hold, such
as the renderer and a counter's range.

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

Before each push that adds or changes test resources, evidence or a list
of scenes such as [regression-programs.md](regression-programs.md), the
draft's first one included, check every commit it adds. Git keeps a
committed file in its history even after a later commit deletes it, and
the branch's final diff doesn't show such a file.
`git log -c --name-status origin/main..HEAD` lists each commit's message
and files, and `-p` in place of `--name-status` shows the files' text.
It doesn't show what a binary file holds: open each one. Read all of it,
for the things above and for absolute paths, inside JSON strings too.
Read a description, an issue or a comment about any of them in the same
way before you post it or an edit of it, since GitHub keeps the earlier
versions.

`.gitignore` keeps the usual output of a run out of `fixtures/`, but it
knows files only by their names. If a commit holds something that can't
be committed, remake the unpushed commits so that none of them holds it.
If it's already pushed or posted, tell the maintainer you work for at
once, through the coordinator if you have one, without a public comment
or description that points to it. The maintainer decides how it is
removed.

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
