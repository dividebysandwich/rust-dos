# The run lock for agents

How to install `rust-dos-lock`, where the lock is and how holds are
inherited, and the reasons for the rules about ports and the dummy audio
driver. The rules that always apply are in [AGENTS.md](../AGENTS.md),
"Several agents on one machine". This page adds to them and replaces
none of them. "The run lock" in
[CONFIGURATION.md](../CONFIGURATION.md#the-run-lock) describes the
lock's options and commands.

## Installing it

To install or replace the program, build it
(`cargo build --release --bin rust-dos-lock`, which links no SDL) and
copy it to a folder on `PATH` such as `~/bin`. Windows can't overwrite a
running program. So a copy inside a target directory can't wrap a build
into that directory, and copying over the installed program fails while
a job runs or waits under it.

## Holds inside holds

A program inside a wrapper inherits its hold through
`RUST_DOS_RUN_LOCK_HELD` and `RUST_DOS_RUN_LOCK_DIR`. It needs both, and
the second must name the folder it would lock itself. A job that loses
its environment on the way, such as one started over ssh, deadlocks. Its
`run-lock: waiting for ...` line on stderr shows it.

## Where the lock is

Unless `RUST_DOS_RUN_LOCK_DIR` or an option names another folder, the
lock lives in `run-lock` in the per-user profile directory
(`%APPDATA%\rust-dos` on Windows, `~/.config/rust-dos` on Linux,
`~/Library/Application Support/rust-dos` on macOS). A hold is an OS file
lock, which ends with its process. On Windows the wrapper runs the
command in a job object.

The protocol is in the module comment of
[`crates/runlock`](../crates/runlock/src/lib.rs).

## Ports

Heavy runs share the lock and run side by side, so with a fixed port two
agents running the same script reach each other's emulators. An emulator
waiting for the lock hasn't opened its port yet either, and its script
then talks to whichever emulator has that port, which can be another
agent's measurement.

## The dummy audio driver

SDL's dummy audio driver doesn't keep real time and its rate changes
from run to run, so the sound queue may run dry however well the host
keeps up, or may not. The table in
[llm-debugging.md](llm-debugging.md#1-start-the-emulator) says what each
kind of run uses.
