---
name: game-polish
description: Play-test a DOS or Windows game in rust-dos, record emulator findings, and normally file issues and validate fixes against the game. Use for requests to polish a game, shake out emulation bugs, or investigate problems found during a gameplay session.
---

# Game polish

Use the rust-dos repository root for the paths below. The session takes
a game and optional minutes, `--no-fix`, and `--no-issues`. Accept an
installed directory, a game package, a disc image, or a name from
`tests/program/gamesuite/catalog.rs`. Ask for the game if missing.
Default to 30 minutes of play. Setup, triage, and repairs are extra.

- `--no-fix` skips repairs and retains issue triage and regression-list
  work.
- `--no-issues` keeps findings and proposed regression-list rows in the
  report, keeps fixtures in the private session directory, and skips
  repairs unless the user specifically requests them. Publish only
  changes within that explicit request.

For multiple games, use separate sessions and a single verified
baseline per commit and feature set. Use one worker per game when
delegation is available, respecting the requested concurrency or up to
three games at once by default, within host limits. Otherwise run the
sessions sequentially. Give each worker its own artifacts and copies of
game media where needed, plus the repository's rules on outside code,
links and attachments. Finish active pull requests through validation or
record their blockers before starting another batch.

## Set up the game and baseline

Read `AGENTS.md` and `docs/llm-debugging.md` before launching. Follow
the current model, approval, shared run lock, and build rules in
`AGENTS.md`. Read `docs/outside-code.md` before judging whose code is
trusted and `docs/writing-tests.md` before running a suite test.

1. Make a private session directory outside the repository. Keep the
   findings, emulator logs, screenshots, profiles and states there.
2. Resolve the game. For a suite entry, follow `docs/game-suite.md`
   to fetch it and copy its installed tree. Copy a local game directory
   or mount it with a private overlay if large. For a package, see
   `GAME-PACKAGES.md`, unpack or copy the game into the private session
   directory, and use the supplied machine settings with private mounts
   and save locations. For a disc image, mount it read-only as a CD-ROM
   with a private writable C: drive. Preserve the source media
   throughout.
3. Use built-in DOS or built-in Windows as appropriate throughout
   installation, play, reproduction, comparisons and fixture replay. For
   Windows, read `docs/builtin-windows.md` and “Windows games” in
   `CONFIGURATION.md`. Use `builtin_windows=true` under `[emulator]` with
   `--config`, or `windows=builtin` under `[game]` with an actual profile
   launch and no `builtin_windows=false` override. Use the documented
   `windows_version` or start with `98se`. Omit Windows system disk mounts,
   `-boot` and operating-system boot commands from game configs. Use a
   separate Windows installation only as a reference system where
   `docs/real-behaviour.md` permits it.
   For a Windows game with Direct3D or OpenGL drawing that runs on both
   `svga_voodoo3` and `svga_toadforce`, choose the card from evidence,
   as "A 3D game that both cards can run: compare them" in
   `.claude/skills/game-polish/SKILL.md` says, and report the choice.
4. If a Windows installer, launcher or game fails, follow “When a game
   doesn't run” in `CONFIGURATION.md`. Save relevant `[W32]` or
   `[W16]` lines and check whether a DOS stub ran. If
   `rust-dos unpack` can extract the supported installer, continue
   with those files and retain the installer failure and extraction
   method in the findings.
5. Play the latest default-branch commit. Follow “Builds of main” in
   `docs/comparing-builds.md` to reuse its verified release build or
   make and publish a complete immutable local build. Use the current
   target slot, free-space, source-touch, `-v`, `tools/build_origin.py`
   and SDL3 rules in `AGENTS.md` and `docs/cargo-targets.md`. Record
   the full commit and settings used for play.

## Play and record findings

Launch plain DOS directory runs with `--no-config -d <private C>`.
Use an explicit private `--config` for other configured runs or launch
the selected game profile. Launch headless on
`--debug-server 127.0.0.1:0` with private stdout,
stderr and `--log` files. Read the bound address from stdout and wait
for it to answer `/api/status` before using it. Use dummy video for
software rendering or `--hidden` with a real video driver when testing
host OpenGL. Ordinary play uses `cycles=auto`. Follow the run-lock and
audio rules before measuring or quoting host performance.

Start the shared watcher in Git Bash or Bash with `curl` and `jq`:

```sh
bash .claude/skills/game-polish/scripts/watch.sh "$host_port" "$session/watch" 5
```

Run it in a managed background session. Pass a bare `host:port`.
It writes `stats.jsonl`, `alerts.log`, and `trouble.log`. Treat shared
play telemetry as leads. To quote a timing or underrun result, follow
`AGENTS.md`, `docs/llm-debugging.md` and “Timing runs” in
`docs/comparing-builds.md`. Verify the audio driver via `/api/stats` or
`/api/underruns`. Every poll has a deadline and honors
`RUST_DOS_QUIET_FLAG`. Stop the watcher and the emulator by their own
PIDs at the end of the session or on failure.

Start the play clock after setup. Cover the intro, menus, sound setup,
gameplay, save/load, settings, later scenes where reachable, and a
normal exit. Drive input through the debug server, then inspect
`/api/screen/text` or the actual `/api/screenshot`. Read the watcher
periodically for slow scenes and emulator gaps. For suspected silence,
check `/api/status?reset_peak=true` between scenes and inspect actual
samples from `/ws/audio` before concluding the scene is silent.

At each new area, save a private state and matching `/api/stats` and
`/api/status` snapshots. Preserve the matching writable drive data if
the state will be reused. For each distinct crash, hang, graphics,
audio, input, timing, performance, UI or emulator gap:

1. Capture the nearest pre-failure state if possible, a screenshot,
   relevant log lines and status. Reproduce once and record frequency.
2. Briefly narrow the cause. For a slow scene, profile about 30 seconds
   with `/api/profile` and follow `docs/profiling.md`. Profile a 3D game
   with OpenGL on the host's GPU unless asked otherwise, in a session
   started with `--hidden --mute` and without `SDL_VIDEO_DRIVER=dummy`.
3. Record title, settings, steps, expected and actual behavior, artifact
   locations and suspected cause in the private `findings.md`. Keep
   moving through the game and investigate in depth during repairs.

At the end, save the final stats and status, quit normally, and review
the watcher output and play log. Keep the original play log available
for triage. Check uncertain behavior against a real system as described
in `docs/real-behaviour.md`. Apply the “Game fixes” rules in
`AGENTS.md` when a game bug warrants an emulator workaround. For a game
made for Windows 3.1 or Win32s, look first for a shim that already gives
the behaviour it needs (`docs/compatibility-shims.md`).

## Triage and publish

Group symptoms by cause and rank crashes and play blockers first, then
other player-visible defects and performance, then latent gaps. With
`--no-issues`, keep triage in the report and skip issue creation and
comments. Otherwise, search open and closed issues in the origin
repository by symptom, game and affected call or component. Add new
evidence to a matching open issue
under the repository's comment rules. Link a closed issue when a
reproduction confirms a regression. File one issue per remaining cause,
using the repository's existing labels and applicable priority. A
gap without an affected program gets `low-priority` where available
and waits for an affected program. Queue unresolved player-visible
findings as follow-up fix tasks, with the evidence needed to resume.
With `--no-issues`, keep those follow-ups in the private report.

Include game and version, baseline commit, configuration, reproducible
steps and frequency, actual and expected behavior, sanitized evidence
and any grounded suspected cause. Follow `docs/test-resources.md`
before publishing evidence. Keep screenshots, states, proprietary game
data, host paths and secrets private. Record finding-to-issue mappings.

## Fix and validate

Skip this section with `--no-fix`, or with `--no-issues` unless the
user specifically requests repairs. Fix player-visible findings in
rank order, one branch and worktree per cause. Reuse an existing
in-scope pull request after checking authorship
and approval requirements. Independent fixes can use separate workers
and target slots. Keep an issue or report entry for every unresolved
finding with a concrete next step or blocker.

Follow `docs/pull-requests.md` and `AGENTS.md` for opening a draft,
tests, clippy, review, evidence, validation and readiness. Read
`docs/real-behaviour.md` before changing emulated behavior. Add a
regression test when the failure can be reduced to one. Use the
repository's required review in a fresh Codex agent with no inherited
author context. Pass the pull request, worktree and applicable approval
rules. Use a second fresh agent for the required real-behavior evidence
pass. If required tooling or review is unavailable, keep the draft and
record the blocker. Verify review findings before keeping fixes. With
`--no-issues`, address confirmed findings within the authorized repair.
If the lifecycle requires a separate issue, keep the pull request in
draft and report the publication blocker privately.

Reproduce the original failure on the matching baseline and replay the
same scene on the reviewed branch head. Use the original private state
to diagnose locally and replay from power-on or use states from each
build for comparisons. Repeat intermittent cases enough to compare
against the observed frequency and check nearby gameplay. For suite
games, run the applicable scenarios per the project test rules and
inspect changed shots before blessing intentional changes. Follow
`docs/comparing-builds.md` for deterministic output, reached-path
evidence, work counts, required timing and regression-program coverage.

Put the target game's before-and-after evidence in the draft, with the
commits, scene, settings, tests, and trace or counter showing the changed
path. For performance claims give units, counts and measurement window,
and report matched CPU use and FPS where relevant. Keep drafts until the
project's readiness checks pass. Remove completed worktrees when clean
and no longer needed, and release target slots.

## Preserve useful regression scenes and report

Use saved stats, status and log fields to identify paths the game
exercises in `docs/regression-programs.md`. For a representative scene
backed by counters or logs, replay a deterministic fixture from
power-on with fixed cycles and start time. Follow
`docs/test-resources.md` for the plan, configuration and media
manifest. Read the fixture runner and comparison tools' help before
use. Report counts over a stated stretch of emulated time, using
exclusive-lock runs for any published host frame rate. With
`--no-issues`, keep proposed rows in the report and the fixture in the
private session directory. Otherwise, put useful new rows and the
replayable fixture in their own draft pull request under the normal
review requirements.

Report the game, settings, baseline and play duration, coverage,
findings with issue and pull request status, validation, follow-ups and
approval blockers, any regression-list contribution, and the private
artifact directory. Identify candidate slow scenes using the watcher's
`speed`, `fps`, and `cpu_use` fields as diagnostic leads. Quote host
performance figures only from the required exclusive-lock measurements.
