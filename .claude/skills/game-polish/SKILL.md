---
name: game-polish
description: Play a DOS or Windows game in the rust-dos emulator for a set time (30 minutes by default), using rust-dos's built-in Windows for all Windows game testing. File a GitHub issue for every emulation glitch, bug, performance problem and bottleneck found, then fix each one a player sees in its own git worktree and check the fix against the same game. Use when asked to polish, play-test or shake out bugs in a game, or to find and fix what goes wrong when a game runs in rust-dos.
argument-hint: <game> [minutes] [--no-fix] [--no-issues]
---

# Game polish

A play session, then a fix session. Play the game the way a player would,
watch the emulator while doing it, and write down everything that is
wrong. Then file each finding as an issue, and fix each one a player
sees in its own worktree, validated against the game it was found in.

Read `docs/llm-debugging.md` before you start the emulator, and follow it
and the `debug-emulator` skill for launching, input and stopping. This
skill covers what to do on top of that.

## Windows games: use built-in Windows throughout

Run every Windows game and its installer under rust-dos's built-in
Windows. This applies to first launch, runtime setup, play, finding
reproduction, fix validation, baseline comparisons, timing runs and
regression fixtures. Use built-in DOS for DOS games.

Read `docs/builtin-windows.md` and "Windows games" in `CONFIGURATION.md`
before setup. For the headless `--config` launch below and for fixture
replay, set `builtin_windows=true` explicitly under `[emulator]`. If you
launch a game profile, use `windows=builtin` under `[game]` and check for a
`builtin_windows=false` override. The profile setting takes effect only when
the profile is launched. Use the hardware settings in "Windows games" and
the game's documented `windows_version`, or start with `98se` if none is
documented. The version controls the available Windows APIs and requires no
Windows installation or boot disk image.

Never boot a separate Windows installation to install the game, recover
files or registry entries, play, or validate a fix. If the installer,
launcher or game fails, follow "When a game doesn't run" in
`CONFIGURATION.md` and save the last relevant `[W32]` or `[W16]` log
lines. Check whether a DOS stub ran before diagnosing an installer
launcher, installer engine or game failure. For a supported archive,
you can continue play using files extracted with `rust-dos unpack` for
a plain `--config` run. Keep the installer failure as a finding and
record how you obtained the files used for play.

A Windows install can only serve as a separate real-system reference
when `docs/real-behaviour.md` calls for one. Record the built-in Windows
settings with the findings and give this rule to any subagent that
installs, runs or validates the game.

### A 3D game that both cards can run: compare them

This is for a Windows game with Direct3D or OpenGL drawing that runs on
both `svga_voodoo3` and `svga_toadforce`. It leaves out DOS games, games
without 3D acceleration, games whose only 3D is Glide (the ToadForce has
none), and games that need what one card lacks.

Choose the card for the game's package and its almanac entry from what
both show, in the same demanding scene (a fight, not a menu). Reach the
scene on each card by itself: loading a state brings back the card it
was saved with.

1. Draw both cards with the host's OpenGL: start with `--hidden` and
   without `SDL_VIDEO_DRIVER=dummy`, which has no OpenGL, and check
   `renderer` under `video` in `/api/status`. Set `cpu=pentium_iii` and
   `memsize=128` on both, since the defaults depend on the card and a
   ToadForce writes its frame buffer more slowly with an older `cpu`.
   Use the same resolution and detail, and on each card the interface of
   the game that works best there (on the ToadForce, Direct3D before
   OpenGL). Choose the card in the game's options again after a switch.
   `voodoo_scale` is 2 by default and the ToadForce draws at the game's
   resolution, so say which scale the Voodoo3 ran at.
2. Compare the pictures first. A card with a fault that a player sees
   loses to one without, and the fault is a finding. Compare again once
   it is fixed. If both have one, the card with the lesser fault wins.
3. Then turn on what only the ToadForce has, such as bump mapping,
   32-bit colour, cube maps or textures over 256 pixels a side. Check in
   the pictures, or in a separate run with `--trace-3d`, that the game
   uses it. If it improves the picture, the ToadForce wins, unless the
   game drops under 30 fps there (or under its own limit, if that is
   lower) and doesn't on the Voodoo3.
4. Otherwise compare `fps`, `emulated_speed` and `cpu_use` in the
   `frame` object of `/api/stats`, and `frame_times` for stutter, at
   equal settings with `cycles=auto`. `auto` slows the emulated
   processor on a host that can't keep up, so a slow card shows in `fps`
   more than in `emulated_speed`. One run on each card is enough when
   the difference is large. Take more only for a close call that
   matters.
5. With no clear difference, take the Voodoo3 for a game from before
   2000 and the ToadForce for one from 2000 on.

The speeds in steps 3 and 4 are timing measurements: take them in new
runs that hold the run lock exclusive (`docs/run-lock.md`). While the
machine is busy, use the card that steps 2 and 3 point to, else the
Voodoo3, and report that the speeds weren't compared.

Report the card, why it was chosen, and both cards' figures if they were
taken.

## Arguments

- **game** (required): a directory with the game's files, a game package
  (a zip, a 7z archive or a folder, see `GAME-PACKAGES.md`), a game
  disc image, or the name of a game in the game suite
  (`tests/program/gamesuite/catalog.rs`, for example `doom` or `keen1`).
  If none is given, ask which game.
- **minutes** (default 30): wall-clock time to spend playing. Setup,
  triage and fixing don't count toward it.
- **`--no-fix`**: skip Phase 3: file the issues, then go on with the
  regression list, the almanac entry and the report.
- **`--no-issues`**: don't file issues; write the findings to the report
  only, and fix them only if asked. The regression list's rows go in the
  report too, with no pull request, and the scene's fixture stays in
  `$W/fixtures/`.

## Several games at once

Given several games, polish each in a session of its own (a subagent per
game). Use the requested concurrency, or up to three games at once by
default.

When a slot opens, finish the batch's open pull requests before starting
another game. Take each draft through review, evidence and validation,
and mark it ready when it meets the project's pull request lifecycle.
If that lifecycle requires a pull request to stay in draft, record the
blocker on the pull request before using the free slot for the next game.

Every session plays the same commit, so build it once before the first
session starts, as step 3 of Phase 0 describes, and give each session
the build's folder instead of letting it build its own. Each session
reads issues in Phase 2 and starts agents of its own, so give it the
rules in "Links and attachments need approval" and "Outside code needs
approval once per session" in `AGENTS.md` too.

## Phase 0: set up

1. **Work directory.** Put everything from the session in one directory
   outside the repository, in your scratchpad if you have one, else
   `/tmp/game-polish-<game>-<date>`. Call it `$W`. It holds the log,
   screenshots, save states, profiles and `findings.md`.
2. **The game.**
   - A suite game: `cargo test --release --test program
     game_suite::fetch -- --ignored --nocapture` downloads and installs
     it into `~/.cache/rust-dos/game-suite`; copy its installed tree into
     `$W/c`, so the play session doesn't change the cached copy.
   - A directory: copy it into `$W/c` for the same reason, unless it is
     large. Then leave it where it is and mount it with an overlay, so
     it doesn't change: put `C=<directory> -overlay $W/overlay` (with
     the full paths) under `[drives]` in `$W/game.conf`. Start with
     `--config $W/game.conf` in place of `--no-config -d $W/c`, and say
     so in the report.
   - A package: unpack it into `$W/c`, and read its `rust-dos.conf` (or
     DOSBox configuration) for the machine it wants: pass those settings
     on the command line or with `--config $W/game.conf`. For a Windows
     game, configure built-in Windows. Leave out Windows system disk
     mounts, any drive's `-boot` flag, and any `[autoexec]` command
     that boots an operating system.
   - A game disc image: put a private writable C: drive and a read-only
     CD-ROM mount (`D=<absolute disc path> cdrom -ro`) under `[drives]`
     in `$W/game.conf`. You can also mount the CD after launch with
     `IMGMOUNT` or `PUT /api/drive/D` with `"type":"cdrom"` and
     `"read_only":true`, as `docs/llm-debugging.md` describes. Enable
     built-in Windows in the launch config for a Windows game, then run
     the installer from the mounted CD onto C:.
3. **Build** a release build of the default branch's latest commit,
   unless a shared build of that commit is already there; then use that
   one. The build goes into a folder named after the full commit hash,
   outside every worktree and target directory (`$S` below, such as
   `~/rust-dos-builds`), with its debug symbols, its `-v` build log
   checked by `tools/build_origin.py`, and, on Windows, `SDL3.dll` from
   the `lib\x64` folder the build links against (see the README's build
   section; on Linux the build needs SDL3's and ALSA's development
   files). "Builds of main" in `docs/comparing-builds.md` gives the
   rules:

   ```sh
   git fetch origin <default>
   C=$(git rev-parse origin/<default>)
   D=$S/main-$C
   M=../rust-dos-wt/main-${C:0:12}
   if [ ! -e "$D" ]; then
     git worktree add --detach $M origin/<default>
     mkdir -p "$D.part"
     W=$(cd $M && { pwd -W 2>/dev/null || pwd; })
     # Windows: rust-dos.exe, rust_dos.pdb (an underscore) and SDL3.dll.
     (cd $M && cargo build --release -v) > "$D.part/build.log" 2>&1 &&
       python -I $M/tools/build_origin.py --worktree "$W" \
         --target-dir "$W/target" --part rust_dos:src/lib.rs \
         --part rust_dos:src/main.rs "$D.part/build.log" &&
       cp $M/target/release/rust-dos "$D.part"/ &&
       mv "$D.part" "$D"   # appears whole, never half-copied
     git worktree remove --force $M
   fi
   BIN=$D/rust-dos
   ```

   Every session that plays this commit runs `$BIN`, and every
   comparison of a fix with the default branch runs it as the default
   branch's side, so several sessions build it once. Never write into a
   folder that holds a build: a newer commit gets a folder of its own,
   since the default branch moves during a long run and Windows can't
   replace a program that is running. Record the commit (`$C`): every
   finding is against it.
4. **Launch** headless on a free port, with the log in `$W`. For a
   Windows game, replace `--no-config -d $W/c` below with
   `--config "$W/game.conf"` containing the built-in Windows settings
   and drive mounts from setup.

   ```sh
   : > $W/rust-dos.out
   SDL_VIDEO_DRIVER=dummy \
     "$BIN" --no-config -d $W/c --log $W/rust-dos.log \
     --debug-server 127.0.0.1:0 > $W/rust-dos.out 2> $W/rust-dos.err &
   echo $! > $W/emu.pid
   end=$((SECONDS + 120)) H=
   while [ "$SECONDS" -lt "$end" ]; do
     [ -n "$RUST_DOS_QUIET_FLAG" ] && [ -e "$RUST_DOS_QUIET_FLAG" ] && break
     H=$(grep -om1 '127\.0\.0\.1:[0-9][0-9]*' $W/rust-dos.out) && break
     sleep 0.2; done
   [ -n "$H" ] || { kill $!; echo "no address"; }
   ```

   Every poll or retry loop of a session, this one, the watcher (step
   5) and any later one, has a deadline, ends when the quiet flag is
   there, and is stopped by the session before it reports ("Poll loops"
   in `docs/run-lock.md`). When this loop ends without an address, the
   emulator is stopped: launch again, once the flag is gone if it was
   there.

   With no window the sound goes to the null output. Never add
   `SDL_AUDIO_DRIVER=dummy`: SDL's dummy audio driver doesn't keep real
   time and must not be used for any measurement. To file a timing
   or underrun finding, rerun it on a real device with `--mute`
   (`SDL_AUDIO_DRIVER=wasapi` on Windows), or with `--audio-output null`
   on a machine without one, and quote `audio_driver` from `/api/stats`
   or `/api/underruns`.

   Use `--deterministic --cycles N` only if you need exact repeats; a
   player's session normally runs at `cycles=auto`, which is part of what
   is being tested.
5. **Start the watcher**, so speed drops and log trouble are recorded
   while you play without spending context on them:

   ```sh
   .claude/skills/game-polish/scripts/watch.sh $H $W/watch 5 &
   ```

   It writes `stats.jsonl` (speed, frame rate, CPU use, video mode, audio
   peak and underruns every 5 s; the peak is the loudest sample since your
   last `reset_peak=true` read, below, so it rises when sound starts and
   stays up after the sound stops), `alerts.log` (samples that ran slower
   than real time or saturated the host thread) and `trouble.log` (log lines
   such as `Unhandled`, `Unknown`, `Invalid opcode`, panics). It stops when
   the emulator does, after 4 hours, or when the quiet flag is there. Start
   it again once the flag is gone.
6. **Note the start time.** Play until `minutes` have passed since now.

## Phase 1: play

Play for the whole time, and cover as much of the game as you can rather
than replaying one level. A useful order:

1. **Install and setup programs.** Run `SETUP`/`INSTALL` if the game has
   one; choose each sound card the setup offers in turn, if time allows.
2. **Title, intro and menus.** Watch the intro through once, then open
   every menu and options screen.
3. **The game itself.** Start a new game and play: move, fight, open
   doors, collect things, die, use the in-game save and load, change the
   detail level or screen size, pause and quit to the menu.
4. **Later content.** Use the game's level select, cheat codes or the
   emulator's cheats, if it has them, to reach later levels, bosses and
   the ending, which use code the first level doesn't.
5. **Exit to DOS.** Quit the game properly and check the prompt comes
   back with a clean screen and the right video mode.

Work in the act-then-look loop. Use `/api/screen/text` in text modes and
`/api/screenshot` in graphics modes, and look at each screenshot rather
than assuming what it shows. Every few minutes, `tail` the watcher's
`alerts.log` and `trouble.log`, and read the audio `peak` in
`/api/status?reset_peak=true`: the loudest sample since your previous such
read (plain reads, the watcher's included, leave it). 0 while the game
should make sound is a lead. Before you file "no sound" or "silent",
record `/ws/audio` over the scene and look for non-zero samples, since a
peak can read 0 when the game made sound, as when another reader reset it.

**Save a state at the start of every new area** (`POST
/api/state/save`), named after where it is, such as
`$W/states/e1m3-start.state`. When something goes wrong, the nearest state
is how the finding is reproduced and how the fix is checked. Save
`/api/stats` and `/api/status` beside it (`e1m3-start.stats.json`,
`e1m3-start.status.json`): the watcher keeps only the speed, the frame
rate and the audio, and Phase 4 reads the card's, the recompiler's and
`idle_skip`'s counts from these.

### What counts as a finding

Report what is wrong in the emulator, not the game's own design. A good
question to ask: would this happen on a real PC of the time? For
Windows behavior, use real Windows or 86Box as specified in
`docs/real-behaviour.md`, and Windows booted in rust-dos only where its
"Real systems booted in rust-dos" allows that: the same glitch there
doesn't show that a real PC has it. If the real system does the same,
it isn't a finding, unless the game needs an emulator workaround for a
known game bug under `AGENTS.md`'s "Game fixes" rules. For a game made
for Windows 3.1 or Win32s, look first for a shim that already gives the
behaviour it needs (`docs/compatibility-shims.md`).

| Kind | What to look for |
|---|---|
| **Crash or hang** | A panic, a freeze, `Invalid opcode`, a triple fault, a return to the prompt with an error, input that stops working. |
| **Graphics** | Wrong colours or palette, flicker, tearing, half-drawn frames, missing sprites or text, garbage on the screen, a wrong aspect or a cut-off picture, a mode switch that fails. |
| **Sound and music** | Silence, crackle, notes that hang, wrong speed or pitch, effects missing, music that stops, underruns. |
| **Input** | Keys lost or stuck, a mouse that drifts or doesn't reach an edge, a joystick that isn't seen. |
| **Timing** | The game running too fast or too slow, a timer-driven delay that is wrong, a setup that misdetects the CPU speed. |
| **Performance** | `emulated_speed` under 1 or `cpu_use` near 100 in `stats.jsonl`, frame rate drops, stutter. Profile it (below). |
| **Emulator gaps** | Lines in `trouble.log`: an unhandled interrupt or DOS function, an unknown port or DSP command. Each distinct one is a finding, even when nothing visible breaks. |
| **Emulator UI** | Wrong on-screen messages, settings that don't apply, the settings window misbehaving with the game. |

### Recording a finding

The moment you see one, before playing on:

1. **Capture.** A screenshot (`$W/shots/<n>-<slug>.png`), the log lines
   around it (`/api/log?limit=100&format=text`), `/api/status`, and a save
   state from just before it if you can get one (load the area's state,
   play up to the moment, save).
2. **Reproduce once.** Load the state and do it again. Write down whether
   it happens every time, sometimes or once.
3. **Narrow it, briefly.** Spend a few minutes, not more, on the likely
   cause: the trace around it, the unhandled call in the log, `pic`,
   `video.vga` or the audio fields in `/api/status`. For a performance
   finding, profile 30 seconds of it:

   ```sh
   curl -s -X POST $H/api/profile -H 'content-type: application/json' \
     -d '{"enabled":true,"duration_ms":30000}'
   # ...play the slow part...
   curl -s "$H/api/profile?wait_ms=40000&format=text" > $W/profiles/<n>.txt
   ```

   The hottest emulator zones and guest places are the bottleneck; see
   `docs/profiling.md`. Profile a 3D game with OpenGL on the host's GPU
   unless asked otherwise ("OpenGL first" there), in a session started
   with `--hidden --mute` and without `SDL_VIDEO_DRIVER=dummy`.
4. **Write it down** in `$W/findings.md`: a number, a short title, the
   kind, what you did, what happened, what should have happened, how often,
   the files you captured, and the suspected cause if you have one.

Then play on. The fix session is the place for long investigations; the
play session is for coverage.

### When time is up

Save `/api/stats` and `/api/status` once more (`$W/end.stats.json`,
`$W/end.status.json`), then quit the game, stop the watcher, and stop
the emulator by its own PID (`kill $(cat $W/emu.pid)`), never with
`pkill`. Copy `$W/rust-dos.log` to `$W/play.log`: Phase 3's runs
replace it. Read through `stats.jsonl`, `alerts.log` and `trouble.log`
once more for findings you didn't record while playing, such as a speed
drop in one video mode.

## Phase 2: triage and file issues

1. **Merge duplicates.** One finding for each cause: five flickering
   screens with the same unhandled VGA register are one issue.
2. **Check what is already filed.** Search the repository's open and
   closed issues for each finding (its error message, the port or
   function, the game's name). If an open issue covers it, add a comment
   there with the new evidence instead of filing another (with approval
   first where "Comments on issues" in `AGENTS.md` asks for it); if a
   closed one does, it is a regression, so file it and link the old one.
3. **Rank.** Crashes and hangs first, then what breaks play (lost input,
   missing graphics), then sound, performance and cosmetic findings, then
   gaps nothing visible depends on.
4. **File one issue for each.** Skip this with `--no-issues`. Find the
   repository from `git remote get-url origin`, and look at its labels
   first, using the ones that fit (such as `bug`, `performance`,
   `emulation`) and inventing none. Give each issue one priority label:
   `low-priority` for a finding that waits for a game to show it (the
   end of Phase 3 says which), and for the others the one whose
   description fits. Title: what goes wrong and where, such as "Doom:
   music stops after loading a saved game (SB16)". Body:

   ```markdown
   ## What happens
   <one paragraph>

   ## What should happen
   <one paragraph; how a real PC or DOSBox behaves, if known>

   ## How to reproduce
   1. Game: <name, version, where it came from>
   2. Settings: <machine, sound card, core, cycles, other options>
   3. Steps: <from the prompt, or from a described place in the game>
   Happens: <every time | sometimes (n of m) | once>

   ## Evidence
   <log lines, status fields, profile excerpt; the screenshot>

   ## Suspected cause
   <the code or the missing feature, if found; else "unknown">

   Found at <commit> during a <minutes>-minute play session.
   ```

   Screenshots and save states can't be attached through the API:
   describe what the screenshot shows, and keep the files in `$W` so the
   fix session can use them. Never write them to the repository: they
   hold the game's data. Take the host's paths out of what you quote
   (AGENTS.md, "Test resources").

Keep a table of finding number, issue number and title; the fix session
and the report use it.

## Phase 3: fix, each in its own worktree

Skip this with `--no-fix`. If your environment limits you to one branch,
or forbids opening pull requests, ask before going on: put every fix on
that branch as its own commit only if the user agrees.

Fix the issues a player sees, in rank order. The others wait, as the
paragraphs after this list say. For each one:

1. **Make a worktree** from the latest default branch, with a branch named
   after the issue:

   ```sh
   git fetch origin <default>
   git worktree add ../rust-dos-wt/issue-<N> -b fix/issue-<N>-<slug> \
     origin/<default>
   ```

   Independent issues can be fixed in parallel, by subagents that each get
   one worktree, the issue, the paths in `$W` that belong to it, and the
   rules in "Links and attachments need approval" and "Outside code needs
   approval once per session" in `AGENTS.md`. Start builds, and give each
   fix its target directory, as "Several agents on one machine" in
   `AGENTS.md` says: one outside the repository, with several GB free for
   the program's builds and clippy's. Each agent that builds holds one
   target slot for all the fixes it builds, never one that another agent
   builds in at the same time, and releases it when it hands back or won't
   build for an hour ("Target slots" in `docs/cargo-targets.md`, which
   also says how a slot is passed to a subagent, such as the reviewer in
   step 6).
   The default branch's side of every comparison is the shared build from
   Phase 0, not a build of its own.
2. **Find the cause** in the emulator, with the save state and the
   `debug-emulator` skill. Fix the cause, not the one game: a fix keyed to
   a game's name or a program's bytes isn't one, unless the emulator
   already handles that quirk that way.
3. **Add a test** in `tests/` that fails without the fix and passes with
   it, written like the tests around it. Where the finding can't be
   reduced to a test (a timing feel, a performance figure), say so in the
   pull request.
4. **Check the code** the way `AGENTS.md` asks: rustfmt's style for what
   you wrote, without reformatting other lines, and `cargo clippy` clean
   for your code, with `cargo clippy --test <folder>` for a test folder
   you changed. The tests run in CI: its Linux jobs run the whole suite,
   `tests/win32` included, and the Conformance workflow runs the
   conformance tests, which the Linux jobs pass without running them.
   Build a test locally only when it has to run before the push: a
   probe, a test that CI doesn't run, or a failure you have to debug.
   Run it without `--release`, unless the test, its docs or its CI job
   use it.

   Never wait for CI: a run waits in GitHub's queue and takes long, and a
   red run is cheaper to fix after it reports than the work held up while it
   runs. Go on with the next step. Look at the runs each time you come back
   to the pull request and before you report, and fix what a failed one
   shows.

   To show that the new test fails without the fix (step 3), commit the test
   on its own, on top of the unfixed code, and open the draft with that
   commit (step 5). The test has to build without the fix: if CI's job stops
   on a compile error instead of the test's failure, that isn't the
   evidence. Don't wait for that run: commit the fix on top and go on with
   the review (step 6), with the worktree as its target, so that the fix
   reaches GitHub with the review's fixes and the run has the review's time
   to end. Before that push, look at the job that runs the test (a Linux
   job, or the Conformance workflow). If it failed on the test, put the
   run's link and the test's name and failure message in the pull request's
   description. If it passed, the test misses the bug: correct it before you
   push. A push cancels the runs still going, so if it hadn't finished, say
   in the pull request that the failure without the fix wasn't recorded. If
   the test can't build without the fix, because it calls what the fix adds,
   push both together and say so in the pull request.
5. **Open a draft pull request.** Commit in the repository's style, push
   the branch, and open the pull request as a draft. Its description
   follows `.github/pull_request_template.md`, as `AGENTS.md`'s pull
   request lifecycle says, with `Fixes #<N>` under "Related issues" and
   the models under "AI models". It opens with what the player sees on
   main and with the fix. Fill in "Evidence" in step 8, and tick each
   box of the checklist as its step is done.
6. **Review it, and push the review's fixes.** Have a reviewer that
   doesn't share your view of the change run the review: a fresh
   subagent, never a fork of your own context, which would inherit your
   reading of the bug and its blind spots. Give it only the pull
   request's number, its worktree and target directory, the machine's
   rules, and the rules in "Links and attachments need approval" and
   "Outside code needs approval once per session" in `AGENTS.md`, not
   your explanation of the change or why you think it is right. It
   runs, in the worktree, the code review skill (`/code-review`) with
   the prompt in "The review" in `docs/pull-requests.md`, which treats
   the description's claims as unverified and checks each against the
   code. For outside code it works from a checkout of main instead, and
   reads and edits the worktree's files by their paths.

   Then check each finding yourself, as `AGENTS.md` asks: keep the fixes
   of those a test, a trace or a read of the code path confirms, and
   revert a fix only with evidence that rules its finding out (the code
   path, a test that would fail if the bug were real, or what the real
   hardware or Windows does). List each rejected finding and its
   evidence, and the judgement calls, in a comment on the pull request.
   A confirmed finding the pull request doesn't fix gets an issue, linked
   from that comment. Check the code again as the first paragraph of
   step 4 says, commit, and push to the pull request's branch.
   Validation in step 7 runs on this pushed head, never on the code from
   before the review: if validation leads to more changes, push them,
   and run the review again on what changed.

   A fix that changes what the emulated BIOS, DOS, Windows or hardware
   does for a program also gets the evidence pass in `docs/real-behaviour.md`
   after the review's fixes are pushed, from another fresh subagent
   given the same things as the reviewer. Settle its findings as that
   section says, and push, before step 7.
7. **Validate against the game.** Build the worktree's release binary
   from the pushed head. A quick build will do only with
   `--deterministic`, or at fixed `--cycles` where it keeps up ("Choosing
   a build profile" in `docs/llm-debugging.md`). Then run the game as in
   Phase 0 with that binary, and with the shared build of the commit the
   branch starts from for the default branch's side (if the branch starts
   from a newer commit than the shared builds, build that commit once
   into a folder of its own, as in Phase 0):
   - Load the finding's save state and repeat the steps. A state may not
     load into a build whose machine changed; then replay from the
     prompt with the steps in the issue.
   - The finding is fixed only if it no longer happens, as often as it
     happened before (ten times for one that happened sometimes).
   - For a performance finding, compare both builds from states each
     build saved itself or from power-on. Check the output with
     deterministic runs and count any work the fix removes first
     (`/api/stats`, or the card's and its renderer's counts under
     `video` in `/api/status`). When counts suffice under "Removing
     work" in `docs/comparing-builds.md`, a `check` on the same scene
     can put a number on the gain, but the pull request doesn't wait
     for timing. Otherwise follow "Timing runs" there for the timings
     the change needs. Give the verdict and pairs for any timing.
     `AGENTS.md`'s "Checks in proportion to the change" says which
     comparisons each change needs. For what the 3D cards draw with
     OpenGL, "OpenGL in a deterministic run" in
     `docs/comparing-builds.md` says what to set and compare.
   - Play a few minutes around the place, to see the fix broke nothing
     nearby.
   - Where the game's run is evidence and no test shows the same, commit
     what makes it repeatable in this pull request, as
     `docs/test-resources.md` says: a plan from power-on that reaches
     the finding. If only a state from `$W` reaches it, there is no
     fixture: the pull request describes the place and the steps from
     it, and says that each build started from a saved scene and that
     there is no plan yet. Its files and commit messages give nothing
     about the state.
   - If the game is in the game suite, run its scenarios
     (`GAME_SUITE=<game> cargo test --release --test program
     game_suite:: -- --ignored --nocapture`); if the fix changes the
     hashes on purpose, look at the new shots before blessing them.
8. **Write the evidence before marking the pull request ready.** Put
   the positive comparison from step 7 under the template's "Evidence"
   heading in the pull request description. Start with what improved on
   the branch and how the comparison shows it. Give the main and
   reviewed branch commits, the game and scene, the settings and
   measurement window, and the trace or counter that shows the changed
   path ran.

   For a performance change, put the main and branch figures side by
   side. Name the metric and its unit. If reporting a rate, show the
   raw counts and what they are divided by. Report what stayed the
   same in the output and explain any differences in matched live
   frames. For a removed-work claim, explain what the counter counts
   and where any new work runs, so the reader can see why counts
   suffice under "Removing work" in `docs/comparing-builds.md`. Don't
   call counts a host speed-up. If the change needs timing, include the
   required timing verdict and figures. Counts and passing CI don't
   substitute for a required timing.

   For timed runs, report main and branch CPU use and FPS together
   when meaningful, from the same matched measurement window. Say
   what the CPU figure measures (for example, host CPU time per
   emulated second), what frames the FPS counts, and whether a frame
   cap applies. Keep these numbers with the performance comparison,
   separate from the output check. If host timings were not taken,
   say why. Don't infer CPU use or FPS from counts or add a timing
   requirement to a change that qualifies on removed work alone.

   Keep the target game's proof visible even when details are in a
   fixture or log. "Evidence" also lists the tests and how to repeat the
   check. "Regression check" reports the other programs. Neither the
   tests nor those programs substitute for the positive comparison. If
   evidence is missing, say what's pending and keep the pull request a
   draft. If validation fails, go back to step 2. When one session runs
   under a coordinator, send the coordinator the evidence and let it
   mark the pull request ready.
9. **If it can't be fixed** in reasonable time, comment on the issue with
   what you found (with approval first where "Comments on issues" in
   `AGENTS.md` asks for it), and go on to the next one. Leave the draft
   pull request, if there is one, and the worktree for whoever goes on
   with it, and say where they are in the report.

A finding that isn't fixed in this session, and that a player of the
game sees, is follow-up work: a picture or a sound that is wrong, a
crash or a hang, input that is lost, a feature the game or its setup
uses that doesn't work, a scene measured in the game that runs below
full speed or keeps `cpu_use` near 100 (a slower host plays it below
full speed). Don't ask the user whether to take it on. List it in the
report's follow-ups (Phase 6) with what the fix needs, so that it is
queued as a fix task of its own: by you, if you go on working, or by
whoever runs the session.

A finding no game or program shows isn't fixed in this session and
isn't queued: a gap in the log that nothing a player sees, hears or
does depends on, a case the specification or Windows has that no
program reaches, an edge a review found by reading the code. "Issues
that wait for a program" in `docs/pull-requests.md` says which programs
count. The finding's issue (from Phase 2, or from the review in step 6)
says what the real system does and carries the `low-priority` label;
list it in the report apart from the follow-ups. With `--no-issues`,
the report alone lists it. It is picked up when a game shows it: that
game is added to the issue, and the label is raised to the priority the
game's problem calls for. Two more kinds stay out of the follow-ups,
each with its reason in the report: the game's own behaviour, which the
real PC shows too, and a fix that needs a decision with no clearly
better option, which the report puts to the user.

Remove each worktree (`git worktree remove`) once its pull request is
ready for review and nothing in it is still needed.

## Phase 4: the regression list

`docs/regression-programs.md` lists, by area of the emulator, the
programs a pull request's "Regression check" runs. A game the session
played is worth listing where it works an area hard or alone uses
something in it; a heavy scene below the game's frame cap is worth more
than one at it.

- Find the areas the session's runs reached, from what Phase 1 saved:
  the `.stats.json` and `.status.json` files beside the states and at
  the end (the card, its renderer and its counts, `dynrec`,
  `idle_skip`), `stats.jsonl` (the frame rate and `cpu_use`), and
  `$W/play.log`'s `[W32]` and `[DOS]` lines (the DLLs, APIs and file
  calls the game used). Only what a counter or log line shows counts;
  an area the game only looks like it would reach stays out.
- Keep the scene where the next pull request can replay it. A plan
  from power-on is the form to keep: record it with `--deterministic`,
  a fixed `--cycles` and `--start-time` on the session's build, up to
  the heaviest scene reached. Commit it with its configuration,
  `files.json` and README in `fixtures/<program>/`, as
  `docs/test-resources.md` says, with its checks before each push: no
  paths of this machine, states, overlays, screenshots, game files or
  files the game wrote. Add the shared runner, `fixtures/run.py`, if it
  isn't there yet, and extend it if it can't play the plan. States stay
  outside the repository, and nothing about one goes in a committed
  file or a commit message. A state saved during play mounts C: from
  `$W/c`, which goes with `$W`, and doesn't hold what the game wrote
  there: keep one only with a copy of C: as it was at the save, and
  name it with the build that saved it. A private note next to it says
  that the load takes that copy as its `"folders"`
  (`docs/llm-debugging.md`, "Loading a state in another run").
- If the game isn't in the list, or reaches rows it isn't in yet, add
  it to each such row with the figure that shows it and why it fits,
  and add its scene to "Fixture scenes". The figure is a count over a
  stated stretch of emulated time at the scene's `--cycles` (calls,
  triangles or writes), taken from a replay of the scene as the rows
  give theirs. The session's own per-second rates and `fps` come from
  a run at `cycles=auto` that shared the machine, and depend on the
  host; a frame rate goes in only from a run that held the run lock
  alone (AGENTS.md, "Several agents on one machine").
- Put it in a pull request of its own that changes only the list, the
  scene's fixture and what the shared runner needs for it, and take it
  through AGENTS.md's lifecycle like any other. Other sessions' list
  pull requests edit the same rows and the same runner: when one
  conflicts with main, merge main in, keep every game's entry, and keep
  one runner that plays every plan.

## Phase 5: the almanac entry

Once the session's fixes are settled (with `--no-fix`, once the issues
are filed), prepare the game's entry for almanac.rust-dos.com, or bring
the one it has up to date (`docs/compatibility.md`, "Sharing your
settings"):

- the settings the game was played with, the card chosen above, and a
  rating that fits the problems still left;
- notes with what a player has to know: the patch it needs, how to start
  it, a problem that is left;
- its speed range, measured as `docs/speed-ranges.md` says. Read that
  page before you measure: a lower speed at which the pictures look fine
  can still run the game in slow motion.

Print the entry with `rust-dos --game NAME report --speed-range
--dry-run`, and put it in the report to the user together with the notes,
which the dry run doesn't print. Leave `--speed-range` out if the game
has no range, or if its range came from the almanac: `report` refuses
both. Sending the entry publishes it, so send it only if the maintainer
you work for has said that you may.

A report replaces an earlier one only if it comes from the same profile
or has its key (`--key`). Otherwise it is a second report. Check that the
gamepad mapping, the touch settings and the speed range are in the new
one, and read the entry in the almanac afterwards.

## Phase 6: report

Finish with a short report to the user:

- the game, the settings, the commit, and how long you played;
- what you covered, and what you didn't reach;
- a table: finding, kind, issue, pull request (draft or ready),
  validated (yes, no, or how), and what is left;
- the follow-ups: each finding not fixed that a player sees, with its
  issue, what the fix needs and the save states for it, to be queued as
  fix tasks without asking; the issues no game shows yet, which wait
  for one; and the findings left out of both, with the reason;
- what waits for approval: the text of each comment not posted yet,
  each link or attachment the work needs, with what `AGENTS.md` says to
  send when asking for it, and each use of outside code, with what
  `docs/outside-code.md` says to give;
- the regression list: the rows the game went into and the pull request
  (or, with `--no-issues`, the rows themselves and where the fixture
  is), or why it went into none;
- the speed figures from `stats.jsonl`: the slowest scenes and their
  `speed`, `fps` and `cpu_use`;
- for a 3D game that both cards can run, the card chosen and why;
- the almanac entry, sent or waiting for approval, with the speed range
  and the figures behind it, or why it has none;
- where `$W` is, with the save states and screenshots, since they aren't
  in the issues.
