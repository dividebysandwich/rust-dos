# Target directories that several worktrees use

The reasons for the rules about target directories and `-j`, and the
check to make before a build starts beside others. The other rules are
in [AGENTS.md](../AGENTS.md), "Several agents on one machine". Apart
from that check, this page adds no rule and replaces none.

## Separate and reused directories

Builds that share a target directory wait for each other ("Blocking
waiting for file lock"), and each one overwrites the binaries the one
before it built.

A reused directory keeps the compiled dependencies, so a build of
another worktree, after AGENTS.md's touch, compiles only the workspace's
crates again. A compiler cache such as sccache doesn't do this across
directories: its cache keys include the target directory's path, so a
new directory gets no hits.

## Why the files are touched

Cargo judges the workspace's crates by their files' modification times.
In a target directory that another checkout used last, a worktree's
files can be older than that build. Cargo then uses the other checkout's
crates and exits with 0 (#818).

Every file is touched because the crates left alone could be a third
checkout's. `git status` comes before the build because it can update
git's index, which `build.rs` watches. A touch between a build and the
runs of its tests makes cargo compile the tests again.

## Sharing the processors

Cargo starts as many jobs as there are processors, and every agent's
build does. rustc's memory grows with its jobs. Past AGENTS.md's limits
the machine thrashes, and on Windows rustc and the linker can run out of
memory (`os error 1455`, the paging file is too small).

A fixed `-j 2` for every build leaves a build that runs alone with two
of the processors for the rust-dos crate, which is most of what a build
in a reused target directory compiles.

## Starting a build beside others

Make this check where builds take turns to save memory: a build starts
only when a token or a coordinator gives it the turn.

- A build is a cargo command that compiles, `cargo test`, `cargo nextest
  run` and `cargo clippy` included, until it ends. A script that runs
  several under one hold of the run lock is one build. It takes the turn
  once, with the most jobs and the highest peak of its commands.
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
same number of jobs has been measured on your machine, use that. The
peak is the most memory (as defined below) its processes use together at
one moment, measured while the machine has RAM to spare.

The table doesn't cover release builds in `libretro/` and `web/`, which
optimize the whole program at once (`lto = true`). Without a measured
peak, such a build runs alone: it doesn't start beside another, and none
starts beside it.

The check needs these figures, all read at about the same time:

| Figure | Windows performance counter | Linux |
|---|---|---|
| Memory a process uses | Process: `Working Set - Private` | `RssAnon` in `/proc/PID/status` |
| Available RAM | Memory: `Available Bytes` | `MemAvailable` in `/proc/meminfo` |
| Free commit | Memory: `Commit Limit` minus `Committed Bytes` | not needed |

The first is the private memory that a process has in RAM. What was
paged or swapped out doesn't count, since it can need RAM again. On
another system, use figures that mean the same. If you can't read the
available RAM or, on Windows, the free commit, don't start a build
beside others.

1. **Take the turn.** Only the build that has the turn checks and
   starts. Take the turn before the run lock, never while holding the
   lock: the build that has the turn could be waiting for it. Keep the
   turn until the build runs and its jobs and planned peak are recorded
   where the next check will see them, then pass it on. A build that
   still waits for the run lock doesn't run yet. Record a build that
   starts alone too. For one that has to run alone, record `alone` in
   place of its peak. A build's name in the run lock can be the record
   (`--name NAME-j2-12GB` or `NAME-j2-alone`): `rust-dos-lock status`
   shows it until the build ends.
2. **Look for other builds.** Count those that `rust-dos-lock status`
   lists, waiting ones included, and any others whose cargo is running.
   If there are none, choose `-j` by AGENTS.md's rules and start the
   build: the next steps are only for a build beside others. If you
   don't know the jobs of one of them, or one of them or the new build
   has to run alone, go to step 6.
3. **Choose the jobs.** Follow AGENTS.md's rules on `-j`, and keep the
   jobs of all the builds together within the number of logical
   processors. If none are left, go to step 6. Give each build its own
   target directory.
4. **Add what the other builds can still take.** For each one, take its
   peak minus the memory its cargo, compiler and linker processes use
   now. If you can't tell how much it uses, count its whole peak. If it
   uses more than its peak, go to step 7: the peak no longer shows how
   much more it can take.
5. **Add the new build's peak and a margin.** The margin is 4 GB, for
   what everything else, such as emulators, may take on top of what it
   uses now. Start the build only if at least this total of RAM is
   available and, on Windows, at least one and a half times the total of
   commit is free.
6. **If the build can't start, use fewer jobs or wait.** If only memory
   is short, use fewer jobs, even fewer than AGENTS.md's `-j 2`, and go
   back to step 4 with the figures read again. If that isn't enough, or
   something else stops the build, keep the turn until one of the other
   builds ends, then go back to step 2. Don't count on memory before
   it's free.
7. **If a peak was too low, stop and raise the peaks.** It was too low
   if a build uses more than its peak or runs out of memory (such as
   `os error 1455` on Windows, or a compiler or linker that Linux
   kills), or if the machine starts thrashing. Start no build beside
   another until all the running ones have ended: if you have the turn,
   keep it until then, and go back to step 2. From then on, plan for one
   and a half times the peaks used so far, measured ones included, and
   raise them again for each new problem. One problem raises them once,
   however many checks see it. Record the raise and its problem with the
   token or the coordinator, so that all later checks use it. A peak
   measured after that replaces the raised one for its kind of build.

For example, a running `-j 2` build that uses 5 GB can still take 7 GB.
A second `-j 2` build needs 12 GB, so with the 4 GB margin it can start
with 23 GB of RAM available and, on Windows, 34.5 GB of commit free. If
the first build has only just started, count its whole 12 GB: the second
then needs 28 GB of RAM and 42 GB of commit. With `-j 1`, the second
needs 22 GB of RAM and 33 GB of commit.

A build's memory grows after it starts, so the free memory alone doesn't
show whether there's room for another. Two builds that check at the same
moment would also count the same free memory.
