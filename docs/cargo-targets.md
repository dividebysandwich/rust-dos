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

Make this check where builds take turns to save memory. It works for any
number of builds and any amount of memory.

Plan for a build's peak, its link step included, to be about **6 GB for
each of its first two jobs and 2 GB for each further one**. Two jobs can
compile the rust-dos crate at the same time, and those take the most:

| `-j` | Peak memory |
|---|---|
| 1 | 6 GB |
| 2 | 12 GB |
| 4 | 16 GB |
| 8 | 24 GB |

These are approximations, for debug and release builds alike. Where you
have measured the peak of the same kind of build with the same `-j` on
your machine, use that.

1. **Check and start one build at a time.** Only the build that has the
   turn checks and starts. Before you pass the turn on, record the
   build's `-j` where the next check will see it.
2. **Add what the running builds can still take.** For each one, take
   its peak minus the private memory its cargo, rustc and linker
   processes use now, or 0 if they use more than that. If you can't tell
   how much it uses, count its whole peak. If you don't know its `-j` or
   its measured peak, don't start another build.
3. **Add the new build's peak, and 4 GB for everything else.** Start the
   build only if that much RAM is available. On Windows, the free commit
   also has to be at least one and a half times the total.
4. **If there isn't enough, use a lower `-j` and check again, or wait.**
   Don't count on memory that a running build will free when it ends.
5. **Keep the jobs of all the builds together within the number of
   logical processors**, and give each build its own target directory.
6. **If a build runs out of memory** (`os error 1455` on Windows) **or
   the machine starts thrashing**, start no build beside another until
   the running ones end. Then plan for higher peaks.

For example, a running `-j 2` build that uses 5 GB can still take 7 GB.
A second `-j 2` build needs 12 GB, so with the 4 GB for everything else
it can start with 23 GB of RAM available and, on Windows, 34.5 GB of
commit free. If the first build has only just started, count its whole
12 GB: the second then needs 28 GB of RAM and 42 GB of commit. With
`-j 1`, it needs 22 GB of RAM and 33 GB of commit.

A build's memory grows after it starts, so the free memory alone doesn't
show whether there's room for another. Two builds that check at the same
moment would also count the same free memory.
