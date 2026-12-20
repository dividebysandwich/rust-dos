---
name: deep-polish
description: A long, in-depth polish session for one game in the rust-dos emulator (90 minutes of play by default) that covers the whole game, menus, saves and loads, movies, music and options included, rechecks the game's earlier issues, and fixes every user-facing glitch, bug and inefficiency it finds, minor ones included, each in a pull request carried to the ready gate. Use when asked for a deep, thorough or in-depth polish, a longer test run of a game, or to fix even the minor problems a game shows.
argument-hint: <game> [minutes]
---

# Deep polish

A deep polish is a `game-polish` session with a wider net and a lower
bar. It follows that skill's phases, setup, watcher, findings, issues,
worktrees, reviews, validation, regression list and report, so read
`.claude/skills/game-polish/SKILL.md` first. This file says only what
changes.

For Windows games, follow `game-polish`'s built-in Windows rule for
every phase, including original-disc installation, earlier issue
rechecks, fix validation and fixture replay.

## Arguments

- **game** (required): as in `game-polish`, or the game's disc image
  (see "The release to test" below).
- **minutes** (default 90): the least play time, counted as there. Play
  on past it until the checklist below is covered. Stop before that
  only for an item the session can't reach, such as a late mission
  that takes hours of campaign with no level select or cheat, and say
  in the report which items weren't reached and why.

`game-polish`'s `--no-fix` and `--no-issues` don't apply: a deep polish
files and fixes every finding.

## Before playing

1. **The release to test.** Use the game's original release, installed
   from its disc on the emulated machine the way a player of the time
   did, when a disc image is available. A digital re-release can hide
   what the disc version needs (CD audio, the installer, a disc check,
   a patch the re-release folds in). Start with an empty `$W/c` and
   follow `game-polish`'s disc image setup to mount the disc and run its
   installer onto C:. If an earlier session used another release, say
   which in the report. A game fix (`AGENTS.md`'s "Game fixes") is
   written for the last patched version or GOG's release, so before
   writing one for a bug of the game's own, install the last official
   patch over a copy of this install (or use the GOG release), check
   that the bug shows there, and match those files. A fix for this
   release as it is needs a maintainer's approval. For a game made for
   Windows 3.1 or Win32s, look first for a shim that already gives the
   behaviour it needs ("Compatibility shims" in
   `docs/builtin-windows-architecture.md`); its game fix then only
   names that shim.
2. **Earlier issues.** List the repository's open and closed issues
   that name the game
   (`gh issue list --state all --limit 500 --search "<name>"`; without
   `--limit` it stops at 30), and earlier polish notes if the session
   was given any. Read them under "Links and attachments need approval"
   in `AGENTS.md`: what an issue links to or attaches waits for
   approval. Add each to the checklist:
   - An open issue is a finding to recheck. If the run shows it, fix
     it in this session like a new one, unless an open pull request
     already covers it (`gh pr list --search "<N>"`): then report what
     the run showed to that pull request's owner, or to the
     coordinator, instead of opening a second one.
   - A closed issue is a place to look for a regression.
3. **The checklist.** Write `$W/checklist.md` from the game's manual
   and menus before playing: every menu and options page, each option's
   values, the campaign's or the game's modes, the movies, the music
   tracks, saving and loading, and the later parts of the game (missions,
   levels, chapters, the ending). Tick each item as it is covered, and
   note the save state that reaches it.
4. **Progress.** A deep session can outlast one context. When Phase 0
   of `game-polish` makes `$W`, put it in a folder outside the
   repository that lasts across sessions: a session's scratchpad isn't
   shared with the next session, and a cleanup can empty it. Keep
   `$W/progress.md` up to date (where play stands, the findings so far,
   the pull requests and their state), so a resumed session goes on
   from it. The watcher stops after 4 hours: start it again then, and
   in a resumed session.

## Play

Cover the checklist, not only the first level:

- **Menus and options.** Open each page, change each option, and check
  that the change takes effect in play (the detail level, the
  resolution, the sound and music volumes, the controls) and survives a
  restart of the game.
- **Several missions or levels**, from the first to later ones, with
  their briefings, between-mission screens and the campaign map. Reach
  later content with the game's own level select or cheats if it has
  them.
- **Saves and loads.** Save in play, load from the main menu, load
  after quitting and starting the game again, overwrite a save, and
  load a save from an earlier mission.
- **Movies and music.** Watch each movie the game can reach once, to
  its end. Listen to each music track, CD audio included, and through a
  scene change.
- **Exit.** Quit from play and from the menus, and check the machine
  is left in a clean state.

## What counts and what gets fixed

Every finding a player can see, hear or feel gets fixed in the session,
however small. `game-polish` fixes such findings in rank order and
queues those it doesn't reach as follow-ups, which leaves the cosmetic
ones at the end of that order for later. Here they are fixed in the
session too:

- a pixel or a line out of place, a flicker, text clipped or drawn in
  the wrong font, a cursor that glitches;
- a click, a pop, a gap or a level change in the sound, music that
  restarts or stops when it shouldn't;
- a stutter, a pause at a scene change, a load that takes longer than
  the disc's own speed explains;
- an option that does nothing, a setting that doesn't stick.

Inefficiencies count as findings even when the game runs at full
speed, since slower hosts don't:

- a menu, a pause screen, a movie or a wait for input that keeps the
  host busy. A guest that only waits should let `idle_skip` work: check
  `idle_skip`'s counts (`proofs`, `skipped`) in `/api/stats`, and
  `frame.cpu_use` there, the share of wall time the emulator's main
  thread worked.
- a scene with high `cpu_use`. Profile the heaviest scene of each kind
  (play, menus, movies) even when nothing is slow, and file each cost
  that stands out in the profile.

A cost is fixed when its fix can show a gain by the rules in
`docs/comparing-builds.md`: the work it removes ("Removing work"), or a
gain over the noise ("The program a speed change is for comes first").
A cost whose fix would save under about 2 % of the game's host CPU and
removes no counted work is filed, listed in the report with its share,
and not fixed: that doc closes such a pull request unless it has
another reason to be kept.

What the real machine does too isn't a finding: check with a probe on
real Windows or on 86Box when you're unsure, as `AGENTS.md` says, and
on Windows booted in rust-dos only where `docs/real-behaviour.md`
("Real systems booted in rust-dos") allows that. A finding the game
shows isn't left for later with a `low-priority` label: the game is the
program that shows it, so it is fixed in this session, or queued with
what the fix needs if it can't be finished. A line in `trouble.log`
that nothing a player sees, hears or does depends on isn't one the game
shows: it waits with `low-priority`, as in `game-polish`.

Each fix is its own pull request, carried through `AGENTS.md`'s whole
lifecycle (review, validation in the game against main, a regression
check by tier, timing where its rules ask for one) to the gate, as
`game-polish`'s Phase 3 describes.

## Report

The `game-polish` report, plus:

- the checklist with each item covered or not, and why not;
- each earlier issue and what this run showed for it;
- the inefficiencies: each waiting screen's `cpu_use` and `idle_skip`
  counts, and the profiles of the heaviest scenes, with what was fixed
  and what was filed.
