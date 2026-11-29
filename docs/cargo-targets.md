# Target directories that several worktrees use

How to check which checkout cargo's crates came from, and the reasons
for the rules about target directories and `-j`. The rules that always
apply are in [AGENTS.md](../AGENTS.md), "Several agents on one machine".
This page adds to them and replaces none of them.

## Separate and reused directories

Builds that share a target directory wait for each other ("Blocking
waiting for file lock"), and each one overwrites the binaries the one
before it built.

In a reused directory, a build of another worktree, after AGENTS.md's
touch, compiles only the workspace's crates again. A compiler cache such
as sccache doesn't do this across directories: its cache keys include
the target directory's path, so a new directory gets no hits.

## Why the files are touched

Cargo judges the workspace's crates by their files' modification times.
In a target directory that another checkout used last, a worktree's
files can be older than that build. Cargo then uses the other checkout's
crates and exits with 0 (#818).

Every file is touched because the crates left alone could be a third
checkout's. `git status` comes before the build because it can update
git's index, which `build.rs` watches. A touch between a build and the
runs of its tests makes cargo compile the tests again.

## Checking the output

A `Fresh` line names this worktree even when the crate is another
checkout's.

The source file in a part's `Running` line is:

- `src/lib.rs` for rust-dos's library (with `--test` for its unit
  tests);
- `src/main.rs` for the program;
- a test folder's `main.rs`;
- or a crate's own `lib.rs`.

These paths start at the workspace's root.

## Sharing the processors

Cargo starts as many jobs as there are processors, and every agent's
build does. rustc's memory grows with its jobs. Past AGENTS.md's limits
the machine thrashes, and on Windows rustc and the linker can run out of
memory (`os error 1455`, the paging file is too small).

A fixed `-j 2` for every build leaves a build that runs alone with two
of the processors for the rust-dos crate, which is most of what a build
in a reused target directory compiles.
