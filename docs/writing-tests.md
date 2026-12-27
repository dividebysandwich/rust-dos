# Writing and running tests

What makes a test catch a regression, where a test goes, how to run the
ones that cover a change, and which CI jobs run which tests. "Checking a
change" in [AGENTS.md](../AGENTS.md) says what to run before a push.
Read this before you add, change or run a test.

## Tests that catch regressions

- Name the failure the test would catch. For a bug, reproduce it on the
  old code when possible. Check that the test fails for the right reason.
- Prefer an integration test through the interface a caller uses. Mount
  the drives, run the guest code or give the tool a plan, then check what
  the caller sees. Use a focused unit test when it makes a boundary case
  easier to reach or a failure easier to diagnose.
- Use real components where possible. At a boundary that needs a stand-in,
  prefer a small stub that supplies inputs or errors. Use a mock to check
  calls or their order only when the interaction itself matters to the
  caller, as with a device protocol.
- Get the expected result independently, from a small worked example, a
  specification or a probe. Don't copy the algorithm into the test, check
  what a helper just set up, or assert a constant or a length the type
  fixes. Check what those values do when used. For a round trip, check
  one side independently too if both sides could make the same mistake.
- Make the result repeatable. Control time, seeds and files. Include a
  case that distinguishes success from a no-op, and check what remains
  unchanged after a failure when that matters.
- Look for coverage before adding a test. Keep cases that catch different
  failures, even if they look alike. Before removing a test, trace each
  distinct check to a surviving case or move it into the replacement.
  Give cases in a loop enough context to identify the failing input.

## Where a test goes and how to run it

- A new test file goes in the folder of the code it tests, with a
  `mod <file>;` line in that folder's `main.rs`. Helpers that one folder
  uses live in it. Those that several use live in `tests/common/`, and
  each folder's `main.rs` declares them with `#[path]`.
- The tests that cover what you changed can run in CI instead of
  locally, in the Linux jobs or, for the conformance tests, the
  Conformance workflow. Locally, run them with
  `cargo nextest run --test <folder> <file>::` (or
  `cargo test --test <folder> <file>::`) for a file in `tests/`, and
  `cargo test --lib <module>` for unit tests. When you change a test
  file, lint its folder with `cargo clippy --test <folder>`.
- Run tests without `--release`, unless they, their docs or their CI job
  use it, as the conformance tests' do.

## Where the tests run

Each of the seven folders in `tests/` with a `main.rs` is a test program
that links the whole crate. `--all-targets` and a plain `cargo test`
build them all. CI does that on every push. Its Linux jobs run the whole
suite, `tests/win32` included, but most tests marked `#[ignore]` don't
run there. The conformance tests pass there without running, as those
jobs have no MinGW: the Conformance workflow runs them, on changes to
what they test. CI's Windows and macOS jobs run none of `tests/win32`
("Tests and CI" in [comparing-builds.md](comparing-builds.md)).

So you don't need to run the suite before you push. Run it locally only
when you can't use CI.
