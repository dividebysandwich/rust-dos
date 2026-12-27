# Target directories that several worktrees use

The reasons for the rules about target directories and `-j`, a tool
that hands out reusable target directories, a tool that makes two of
the checks on cargo's output, when to build or push at all, and the
check to make before a build starts beside others. The short rules are
in [AGENTS.md](../AGENTS.md), "Several agents on one machine". This page
has the checks on cargo's output, the rules on fewer builds and on
limits, and the check before a build starts in full, and replaces none
of AGENTS.md's rules.

## Separate and reused directories

Builds that share a target directory wait for each other ("Blocking
waiting for file lock"), and each one overwrites the binaries the one
before it built.

A reused directory keeps the compiled dependencies, so a build of
another worktree, after AGENTS.md's touch, compiles only the workspace's
crates again. A compiler cache such as sccache doesn't do this across
directories: its cache keys include the target directory's path, so a
new directory gets no hits.

## Target slots

On Windows, check free space on C: immediately before each build. If
less than 20 GB is free, use the
[build-space-cleanup skill](../.agents/skills/build-space-cleanup/SKILL.md)
to inventory disposable output across completed tasks. Check worktrees
and the project's test leftovers on C:. Scan the children of each
dedicated build root, such as `C:/cargo-targets` where configured. That
scan includes per-task directories that the slot list misses.

Reclaim only verified, authorized artifacts. Keep active build output,
reusable slots, and files still needed by other work. Recheck C: after
cleanup and use D: for build output only if C: still has less than
20 GB.

Use a reusable C: slot when possible. If C: has room and all its slots
are held, build in a per-task directory on C: and remove that directory
when the task ends. Game data and disc images keep their designated
locations.

`tools/cargo-slot.sh` keeps a fixed set of reused target directories
(slots) and gives each to one task at a time:

```sh
dir=$(sh tools/cargo-slot.sh claim issue-123)   # prints the slot
# On Windows, check the selected drive against the rules above.
CARGO_TARGET_DIR=$dir cargo build -v
sh tools/cargo-slot.sh release "$dir" issue-123
sh tools/cargo-slot.sh list
```

The helper selects slots by availability. On Windows, check the drive
it returns before starting Cargo. If it claims D: while C: still has
at least 20 GB free, release that claim and use a per-task directory
on C:. If space on C: remains too low after cleanup, release any
unsuitable C: claim before choosing a D: target.

A claim takes a fast slot (SSD) that exists, else creates the next one
while its drive has 20 GB free, else takes a slow slot (HDD). The claim
is a directory next to the slot, made with `mkdir`, with the task's
name and the claim time in it, so a task's name has no spaces.
`release` removes it and keeps the slot's files, and exits with 1 when
the path has no claim. With the task's name, it removes the claim only
while that task holds it. `list` shows each slot, who holds it, since
when, and when it was last written.

A task that ends without `release` keeps its slot. Such claims once
held every fast slot for one to three days, and new builds went to the
slow drive. So when no fast slot is free, a claim first takes over the
fast slot with the oldest claim among those whose claim and last write
are both older than 8 hours. The last write is the newest modification
time in the slot and two levels below it (the profile directories and
their `deps` and `.fingerprint`), which every build changes, so a task
that builds now and then keeps its slot. The takeover goes in the
slot's owner file and in a log. A task that comes back to a slot taken
from it finds another worktree's crates there, which the touch and the
checks below catch when it runs cargo again. They don't catch a
program it built earlier and runs straight from the slot, since the
new holder's builds overwrite it, so a task that runs a program for
hours without building copies it out of the slot first.

An agent holds one slot at a time, whatever number of worktrees and pull
requests it works on, so it claims the slot under a name for the agent,
such as `polish-<game>`, not for one pull request. It claims the slot when
it first builds and reuses it for each of its worktrees, with the touch
and the checks below each time the builds switch worktrees, but never for
outside code, which `docs/outside-code.md` builds in a directory of its
own. It copies a program it runs for long out of the slot, and releases
the slot when it hands its work back or ends it, and also when it won't
build for an hour or more, for example during a long game session; it
claims one again when it next builds. Claiming a new slot for each pull
request and keeping them all once held four of six fast slots idle while
other builds waited on the slow drive. An agent that hands work to others,
such as subagents that fix or review, either passes its slot to one of
them at a time, and then keeps the claim and neither builds in the slot
nor releases it until that one hands back, or has each one claim a slot of
its own and release it before it hands back. A coordinator checks `list`
against the agents still working, and releases a slot whose task has ended
and from which no process runs with `release PATH TASK`, the task's name
taken from `list`, so that it can't free a claim that a takeover made in
the meantime.

The defaults are this machine's: `C:/cargo-targets/rust-dos-slot1` to
`slot6` fast, `D:/cargo-targets/rust-dos-slot4` to `slot6` slow, and the
log in `D:/cargo-targets/cargo-slot.log`. Another machine sets them in
`CARGO_SLOT_FAST` and `CARGO_SLOT_SLOW` (paths separated by spaces) and
`CARGO_SLOT_LOG`. `CARGO_SLOT_STALE_HOURS` and `CARGO_SLOT_MIN_FREE_GB`
change the two limits. The script needs GNU `find`, `date` and `df`,
which Git Bash and Linux have. `bash tools/cargo-slot-test.sh` tests it
in slots of its own.

## Why the files are touched

Cargo judges the workspace's crates by their files' modification times.
In a target directory that another checkout used last, a worktree's
files can be older than that build. Cargo then uses the other checkout's
crates and exits with 0 (#818).

Every file is touched because the crates left alone could be a third
checkout's. `git status` comes before the build because it can update
git's index, which `build.rs` watches. A touch between a build and the
runs of its tests makes cargo compile the tests again.

## Checking cargo's output

Run the cargo commands after the touch with `-v`, keep their output, and
check it before using a result:

- In the first command's output, each workspace package that it needs
  (rust-dos and those in `crates/`) has a `Compiling` or `Checking` line
  with its path in this worktree, and none has a `Fresh` line. A `Fresh`
  line names this worktree even when the crate is another checkout's.
- Each part that the result rests on also has a `Running` line with its
  `--crate-name` and source file: `src/lib.rs` for rust-dos's library
  (with `--test` for its unit tests), `src/main.rs` for the program, a
  test folder's `main.rs`, or a crate's own `lib.rs`. These paths start
  at the workspace's root.

Later commands for the same worktree can reuse those parts, so their
lines are in the earlier output. Another kind of command, profile,
target or set of features can need other parts: check its output for
them. Before `cargo nextest run`, check the output of
`cargo test --no-run -v` with the same build options. If a check fails,
don't use the result: touch the files and run the command again. A
result whose crates can't be traced to its worktree isn't evidence,
whatever its exit code, hashes or built-in commit say.

A package's `Compiling` or `Checking` line can be for a build script or a
test program alone. That's why each part that the result rests on needs
its own `Running` line too.

`tools/build_origin.py` makes AGENTS.md's two checks on saved `-v`
output. It needs Python 3.11, and only reads the logs and the worktree's
manifests. Keep each command's output in a log of its own, and name
every part that the result rests on:

```sh
python -I tools/build_origin.py --worktree C:/src/rust-dos-fix \
  --target-dir C:/targets/slot1 --part rust_dos:src/lib.rs \
  --part rust_dos:src/main.rs --part video:tests/video/main.rs:test \
  build.log
```

- `:test` is for a part that's built as a test (`--test`). The paths are
  full ones, as cargo prints them (`C:/...` and not `/c/...` in Git Bash).
- The result is the last log's. For a later command, give the logs before
  it first, in order, from the first one after the touch. Parts and
  `Fresh` packages count only if the last log's own rustc commands make
  them or link their libraries, so a log with only `Fresh` packages
  fails. That applies to the last log. An earlier log, other than the
  first, can have only `Fresh` packages. No rustc command links a
  program or a build script, so those count only in the log of the
  command that made them. Check that log instead, and its test runs by
  hand.
- Use the log of a command that only builds, such as
  `cargo test --no-run -v`. A line that starts with `error:` or
  `error[` fails, also the one that cargo prints after a failed test. So
  does a test's output if it looks like cargo's lines about packages.
  Doc tests' `rustdoc` commands are skipped and aren't a part.
- It exits with 0 when both checks pass, with 1 when one fails or a line
  is unclear, and with 2 when it can't read an argument, a log or a
  manifest. On Windows, outside Git Bash, cargo uses Windows quoting,
  and an apostrophe in a path can make a command unclear. Nothing turns
  a failed check into a pass.

**A pass means only that the logs meet the two checks for the named
parts.** The rest of AGENTS.md's rules still apply. It can't show:

- that every file was touched, or that `git status` ran before the build
- that the logs are complete and in order, or that no other checkout used
  the target directory since the touch. A cut that takes out a whole line
  can leave no sign.
- which files rustc or a build script read. In one test in #818, a crate
  had the right `Compiling` line but another checkout's files in it.
- which worktree made a library, when two give it the same path. Cargo's
  `.d` files and rustc's other arguments aren't checked.
- that every part was named, that the options are right, that cargo
  exited with 0, or that a program on disk is the one in the log
- builds of `libretro/` or `web/`, which aren't in the root's workspace

`tools/test_build_origin.py` tests it on made-up logs.

## Fewer builds

Builds and CI runs are what most work here waits for: a build takes many
minutes and several GB of memory, and CI's jobs wait in a line that all
pull requests share. So use them for what a decision needs:

- **Build for a decision.** Before a build, name what it decides. If a
  build of equal code can answer that, or if no answer would change what
  you do next, don't build. Code is equal where `git diff --stat` between
  the two commits lists nothing that is compiled into the program or, for
  a test, nothing that the test compiles or reads. The features and the
  profile have to fit too.
- **One build, several questions.** Collect a review's fixes before you
  build. To explore or measure, related branches of your own or trusted
  code can share a build, with a switch for each. Where pull requests
  build on each other, a build of the last one validates all of them if
  they merge together. Build only the program or the test folder that the
  run needs.
- **Don't repeat a test** that CI or another agent has passed on equal
  code, nor after merging a main that changed only other parts.
- **No local check of the web version (wasm)** unless the change is for it
  or for code that only it compiles. CI builds it once the pull request
  is ready, and on main. Don't wait for that job. If it has already
  failed, fix it before the merge. A break found later is fixed on main.
- **Push once,** with the commits collected. A push cancels the pull
  request's older run by itself, except one started by marking it ready.
  Cancel by hand only a run that your own push started, on a commit that
  is no longer the head or that your next push is about to replace. Never
  cancel the only test run of a commit that may merge, a run on main, or
  one of someone else's push.
- **Take your own waiting build out of the line** when its question is
  settled.
- **Order:** first what lets a pull request merge, then measurements that
  decide the next step, then the rest.

This doesn't cut the checks that a pull request needs: clippy, its
review, its evidence pass, its game check, the tests that cover a changed
behaviour, and the runs that a claim about speed rests on ("Checks in
proportion to the change" in AGENTS.md). Repeat one of them only where
these rules ask for it.

## Sharing the processors

Don't hold back a build the work needs while the run lock, the
processors and the memory have room:

- A limit set for other work, such as one build at a time or a low `-j`,
  ends when that work does. Whoever set it checks it again when another
  session starts or ends, and when a job has waited 15 minutes. Agents
  tell their coordinator what waits, and it finds what holds the work
  up. Coordinators and agents change only limits they set themselves.
  That never changes the run lock or the rules here and in AGENTS.md.
  Limits that a maintainer set stay until a maintainer changes them or
  leaves the resources to the coordinator.
- Where builds take turns to save memory, make the check in "Starting a
  build beside others" before any build. Record every build as it says,
  even one that starts alone. Start one beside others whenever its check
  allows it. Pass the turn on once the build runs and is recorded. If
  the build can't start, follow steps 6 and 7 there. Keep its target
  directory until its tests have run and any program you need is copied.

Cargo starts as many jobs as there are processors, and every agent's
build does. rustc's memory grows with its jobs. Past AGENTS.md's limits
the machine thrashes, and on Windows rustc and the linker can run out of
memory (`os error 1455`, the paging file is too small). A build keeps
the jobs it started with when other builds start after it, so only one
that runs where no other agent works takes no `-j`.

A fixed `-j 2` for every build leaves a build that runs alone with two
of the processors for the rust-dos crate, which is most of what a build
in a reused target directory compiles. The jobs also limit how many
threads rustc uses to make a crate's code, so `-j 1` leaves most of the
processors idle even when only one crate compiles.

Tests without `--release` use the `test` profile. It optimizes less and,
unlike release, keeps debug assertions and overflow checks on. The two
profiles don't share compiled crates, so a task that needs both compiles
them for each.

## Starting a build beside others

Make this check where builds take turns to save memory: a build starts
only when a token or a coordinator gives it the turn.

- A build is a cargo command that can still compile or link. This
  includes `cargo test`, `cargo nextest run` and `cargo clippy` while they
  can still start compiler or linker processes. When the owner can
  confirm from the runner's output that compilation and linking are
  complete and no more can start under that hold, tell the coordinator
  or update the build record. Keep the shared run lock while tests run.
  If completion is uncertain, count the build until the hold ends.
- Give separate shared holds to builds and long test replays, emulator
  runs or instruction counts. Take a new turn before acquiring the run
  lock for each later build. When a script runs multiple cargo commands
  under one hold, take one turn with the most jobs and the highest peak
  of its commands. Count that build through the last compile or link
  the script can start, including any gaps between commands.
- Its jobs are what cargo's `-j` sets. For `cargo nextest run` that is
  `--build-jobs`: its own `-j` sets how many tests run at once. Without
  either, and with no other number in cargo's configuration, a build has
  as many jobs as there are logical processors.

Plan for a build's peak, its link step included, to be about 6 GB for
each of its first two jobs and 2 GB for each further one. Two jobs can
compile the rust-dos crate at the same time (the library, and the
library with its unit tests), and those take the most:

| `-j` | Peak memory |
|---|---|
| 1 | 6 GB |
| 2 | 12 GB |
| 4 | 16 GB |
| 8 | 24 GB |

These are approximations, for debug and release builds alike. Where the
peak of the same kind of build (command, profile and features) with the
same number of jobs has been measured on your machine, use that, also
when it is lower than the table's: a `-j 1` build measured at about
5.3 GB on one machine plans for 5.3 GB there. The peak is the most
memory (as defined below) its processes use together at one moment,
measured while the machine has RAM to spare.

The table doesn't cover release builds in `libretro/` and `web/`, which
optimize the whole program at once (`lto = true`). Without a measured
peak, such a build starts alone. While it runs, a measured check under
the rule below is the only kind of build that may start beside it.

The check needs these figures, all read at about the same time:

| Figure | Windows performance counter | Linux |
|---|---|---|
| Private RAM a process uses | Process: `Working Set - Private` | `RssAnon` in `/proc/PID/status` |
| Private commit a process uses | Process: `Private Bytes` | not needed |
| Available RAM | Memory: `Available Bytes` | `MemAvailable` in `/proc/meminfo` |
| Free commit | Memory: `Commit Limit` minus `Committed Bytes` | not needed |

Private RAM counts resident pages. [Private commit][private-commit]
counts private allocations even after Windows pages them out. For a
measured Windows peak, sample both counters across the build's processes
through compilation and linking. Attribute counters to process IDs in
the build's process tree. For each counter, keep the largest sum from
one sample across all commands in the hold. RAM and commit can peak in
different commands. Use representative rebuilds with the same commands,
profiles, features and jobs. A snapshot of an unfinished build or a
run that reused the most expensive artifacts does not establish a peak.

On another system, use figures that mean the same. If you can't read
the available RAM or, on Windows, the free commit, don't start a build
beside others.

[private-commit]: https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information

Other programs on the machine, such as an emulator or another project's
tests, count only through the memory they use, which these figures
already show: no program holds a build back by its name.

1. **Take the turn.** Only the build that has the turn checks and
   starts. Take the turn before the run lock, never while holding the
   lock: the build that has the turn could be waiting for it. Keep the
   turn until the build runs and its jobs and planned peak are recorded
   where the next check will see them, then pass it on. Record a
   measured Windows commit peak separately with the token or
   coordinator. A build that still waits for the run lock doesn't run
   yet. Record a build that starts alone too. For one that has to run
   alone, record `alone` in place of its peak. A build's name in the
   run lock can be the record
   (`--name NAME-j2-12GB` or `NAME-j2-alone`): `rust-dos-lock status`
   shows it until the hold ends. If a runner keeps the hold for tests
   only, use the token or coordinator's record to report that transition.
2. **Look for other builds.** Check `rust-dos-lock status` and the build
   records for every build that can still compile or link, including
   ones waiting for the run lock and cargo running elsewhere. Once
   compilation and linking are confirmed complete for a hold, count its
   tests or replays only through the memory they use and allow for their
   CPU use when choosing jobs.
   When no other build, test, replay or emulator holds or waits for the
   run lock and no other cargo is compiling, choose `-j` by AGENTS.md's
   rules and start the build. When only tests, replays or emulators
   share the lock, continue with zero build headroom for them. If you
   don't know the jobs of another build, or another build or the new
   build has to run alone, go to step 6. An unmeasured LTO build waits
   for the other shared work to finish before it starts. While it runs,
   check the exception below for a measured lint or check command.
3. **Choose the jobs.** Follow AGENTS.md's rules on `-j`, and keep the
   jobs of all the builds together within the number of logical
   processors. If none are left, go to step 6. Give each build its own
   target directory.
4. **Add what the other builds can still take.** For each one, subtract
   the private RAM its cargo, compiler and linker processes use now from
   its planned RAM peak. If you can't tell how much it uses, count the
   whole peak. This is its RAM headroom. If a build exceeds its planned
   peak, go to step 7. Record the largest RAM headroom and the sum of
   all RAM headrooms. On Windows, use each build's measured commit peak
   when available. Otherwise, estimate its commit peak at 1.5 times
   its planned RAM peak. For each running build, subtract the current
   sum of private commit for its processes from that commit peak. Count
   the whole peak if current commit is unavailable. An exceeded commit
   peak, measured or estimated, also goes to step 7.
5. **Add the new build's peak and a margin.** Set aside 4 GB for growth
   elsewhere on the machine, such as emulators. Start only if there's
   room:
   - On Windows, require RAM for the new build's RAM peak plus the
     largest existing RAM headroom. Require free commit for the new
     build's commit peak plus all existing commit headrooms and the
     4 GB margin. Add the 4 GB once in commit units. A build is near
     its RAM peak only while compiling or linking rust-dos. More
     builds can commit memory at once and page out, so commit covers
     every build even when RAM only needs to cover two peaks.
   - On other systems, with no commit to fall back on, all the RAM
     headrooms plus the new build's RAM peak and the 4 GB margin are
     available as RAM.
6. **If the build can't start, use fewer jobs or wait.** If only memory
   is short, use fewer jobs, even fewer than AGENTS.md's `-j 2`, and go
   back to step 4 with the figures read again. If that isn't enough,
   keep the turn and go back to step 2 when another build finishes
   compiling or resources become available. Give one smaller eligible
   command a turn while the first build waits. Then reserve the next
   turn for the first build and let its blockers finish so it can start.
   Read the figures again before every launch.
7. **If a peak was too low, stop and raise the peaks.** It was too low
   if a build uses more than its peak or runs out of memory (such as
   `os error 1455` on Windows, or a compiler or linker that Linux
   kills), or if the machine starts thrashing. On Windows, paging while
   two or more builds compile or link the rust-dos crate at once is what
   step 5 allows for, and doesn't count. Start no build beside another
   until all the running ones have ended. If you have the turn, keep it
   until then and go back to step 2. Raise the affected build kinds'
   planned peaks by half, including measured peaks. Identify a build
   kind by command, profile, features and jobs. Raise the estimate for
   each kind that exceeded its peak or is known to have caused a memory
   failure or thrashing. If the cause of an out-of-memory failure or
   thrashing is uncertain, raise the estimates for all build kinds that
   were running then.
   Keep the existing estimates for other kinds. One problem raises
   them once, however many checks see it. Record the cause and affected
   estimates with the token or coordinator. A later representative
   measurement replaces the raised estimate for its kind of build.

For example, a running `-j 2` build that uses 5 GB of private RAM and
7 GB of private commit can still take 7 GB of RAM. A second `-j 2`
build needs 12 GB. With no measured commit peaks, both are estimated
at 18 GB of commit. Windows needs 19 GB of RAM available and 33 GB
of commit free (11 plus 18 plus 4). Other systems need 23 GB of RAM.
If the first build has just started, count both its whole 12 GB RAM
peak and its 18 GB commit estimate. The second then needs 24 GB of
RAM and 40 GB of commit on Windows, or 28 GB of RAM elsewhere. With
`-j 1`, the second needs 18 GB and 31 GB on Windows, or 22 GB of RAM
elsewhere.

Suppose two `-j 1` builds have measured peaks of 9 and 6 GB private RAM
and 10 and 7 GB commit, respectively. If the first is running at 2 GB
private RAM and 3 GB committed, the second needs 13 GB free RAM
(7 plus 6) and 18 GB free commit (7 plus 7 plus 4). Without measured
commit peaks, the free-commit estimate is 23.5 GB.

A build's memory grows after it starts, so the free memory alone doesn't
show whether there's room for another. Two builds that check at the same
moment would also count the same free memory.

### Running a measured check beside an unmeasured LTO build

When an unmeasured LTO build is the only reason the normal check would
block, the coordinator can give the turn to one `cargo check` or
`cargo clippy` with `-j 1`. Measure its RAM peak and, on Windows, its
commit peak first, using a representative command and target slot.
Use step 3's processor and target directory limits. Take separate turns
for any later build, link or test command that can compile or link.

- Record the check's measured peaks and the machine's start and stop
  thresholds with the coordinator. Keep the regular margin from step 5
  and allow for rapid changes in available memory. Leave at least the
  check's measured peak between each start threshold and its stop
  threshold. Use the start thresholds in step 5 in place of the new
  build's peak and margin, adding the usual headroom of any other
  builds with known peaks.
- With the turn, read the live counters just before launch and start
  only if both applicable thresholds are met. Record the shared hold
  and give back the turn. Only one check admitted this way runs at a
  time.
- Sample the same counters while the check runs. Stop only that check's
  processes, by PID, if it reaches a stop threshold or exceeds its
  planned peak. If it can't be monitored and stopped promptly, wait
  for normal admission. Record the observed peaks and actual result.

For example, one Windows machine ran single-job lints with measured
peaks below 5 GiB RAM and 6 GiB commit. It used start thresholds of
12 GiB available RAM and 20 GiB free commit, and stop thresholds of
6 GiB RAM and 9 GiB commit. Use measured peaks and thresholds that fit
the machine making the admission.
