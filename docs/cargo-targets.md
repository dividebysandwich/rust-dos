# Target directories that several worktrees use

The reasons for the rules about target directories and `-j`. The rules
themselves are in [AGENTS.md](../AGENTS.md), "Several agents on one
machine". This page adds no rule and replaces none.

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

## A second build where builds take turns

Builds take turns where memory is short, and one build at a time can
leave most of the processors idle. On a Windows machine with 16
processors and 31 GB of RAM, one reading during a build showed 9% of the
processors in use. A rustc had 5.1 GB of private memory, with 9.4 GB of
RAM and 23.9 GB of commit free. The build's `-j` wasn't recorded.

A second build needs the memory too. On the same machine, a test build
with `-j 4` used 10.4 GB and took 8.3 GB of the free RAM. That is why the
second build needs 15 GB of RAM and 25 GB of commit free, and why both
take `-j 2`: a build keeps the jobs it started with, so one that started
with more can't make room later. A build's memory also grows after it
starts, so the free memory doesn't show what the first one will still
take. Two builds together haven't been measured, so these limits are a
starting point.

Two builds that check at the same moment would each count the same free
memory. The token or the coordinator lets one build start at a time.
