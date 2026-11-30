# Target directories that several worktrees use

The reasons for the rules about target directories and `-j`, and a tool
that makes two of the checks on cargo's output. The rules themselves are
in [AGENTS.md](../AGENTS.md), "Several agents on one machine". This page
adds no rule and replaces none.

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

## Checking cargo's output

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

## Sharing the processors

Cargo starts as many jobs as there are processors, and every agent's
build does. rustc's memory grows with its jobs. Past AGENTS.md's limits
the machine thrashes, and on Windows rustc and the linker can run out of
memory (`os error 1455`, the paging file is too small).

A fixed `-j 2` for every build leaves a build that runs alone with two
of the processors for the rust-dos crate, which is most of what a build
in a reused target directory compiles.
