# The run lock for agents

How to install `rust-dos-lock`, what to do without it, which runs take
the lock exclusive, where the lock is and how holds are inherited, how
agents' poll loops keep out of timings, and the reasons for the rules
about ports and the dummy audio driver. The rules that always apply
are in [AGENTS.md](../AGENTS.md), "Several agents on one machine". This
page adds to them and replaces none of them. "The run lock" in
[CONFIGURATION.md](../CONFIGURATION.md#the-run-lock) describes the
lock's options and commands.

## Installing it

To install or replace the program, build it
(`cargo build --release --bin rust-dos-lock`, which links no SDL) and
copy it to a folder on `PATH` such as `~/bin`. Windows can't overwrite a
running program. So a copy inside a target directory can't wrap a build
into that directory, and copying over the installed program fails while
a job runs or waits under it.

## Without rust-dos-lock

`tools/run-lock.sh` hands over to an installed `rust-dos-lock` (`heavy`
takes it shared, `measure` exclusive). It keeps its own `mkdir` lock
only for a machine without one. The two locks don't see each other, so a
machine uses one or the other. Read the script's header before using the
fallback: its rules come from clashes that spoiled measurements.

## Shared or exclusive

What the claim quotes decides it. These runs are timing measurements,
take the lock exclusive and need the quiet machine:

- a speed ratio or speed factor;
- a frame rate or frame time;
- a CPU busy or halted share;
- a benchmark score (3DMark, a bench loop, the Unreal or Giants matrix);
- a time taken between two points in the emulated run.

Every other emulator run takes it shared, because its result doesn't
depend on the host's speed: a cursor position, a window's or a saver's
behaviour, a screenshot, an audio capture checked for correctness
(levels, rail counts, clicks), a log or port-write count, a trace, a
breakpoint, a reproduction boot, and a data unpack. "Heavy" in these
docs means such a run. A reproduction boot that also logs how long
something took takes the lock exclusive only if that time is quoted.

Without `--wait SECONDS`, `rust-dos-lock` waits with no limit. An
exclusive request keeps new shared jobs out while it waits for the
running ones to end, so ask for one only when no emulator holds the
lock, and with `--wait`. Exit code 3 then means the command did not
run.

Every rust-dos run takes the lock shared by itself, or exclusive with
`--run-lock-exclusive`. `--no-run-lock` takes none.

A timing pair counts when other processes, whichever they were, used at
most half a core in its window. `tools/timing.py` measures that, records
which processes ran, and runs a pair over the limit again ("Other
processes" in [comparing-builds.md](comparing-builds.md)).

## Holds inside holds

A program inside a wrapper inherits its hold through
`RUST_DOS_RUN_LOCK_HELD` and `RUST_DOS_RUN_LOCK_DIR`. It needs both, and
the second must name the folder it would lock itself. Shared inside
either kind of hold, and exclusive inside exclusive, take nothing, so a
script under `exclusive` may start emulators and wrappers.
Exclusive inside shared exits with 3 instead of waiting for itself. A
job that loses its environment on the way, such as one started over ssh,
deadlocks. Its `run-lock: waiting for ...` line on stderr shows it.

## Where the lock is

Unless `RUST_DOS_RUN_LOCK_DIR` or an option names another folder, the
desktop emulator in explicit portable mode takes its lock in the
portable data folder's `run-lock`. Use the wrapper to share the machine
lock with other installations. The wrapper and ordinary runs keep
`run-lock` in the per-user profile directory
(`%APPDATA%\rust-dos` on Windows, `~/.config/rust-dos` on Linux,
`~/Library/Application Support/rust-dos` on macOS). A hold is an OS file
lock, which ends with its process, so a killed job leaves nothing to
clear. On Windows the wrapper runs the command in a job object, so
killing the wrapper ends the command and its children. On Linux and
macOS a process that the command leaves in the background isn't held, so
check the running processes by command line.

The protocol is in the module comment of
[`crates/runlock`](../crates/runlock/src/lib.rs).

## Poll loops

Forgotten poll loops have stopped timing runs several times: a shell
loop that starts `sleep`, `curl` or `gh` on each turn goes on starting
processes after its agent has moved on. So every poll or retry loop
that an agent starts, in a script or a tool such as a monitor:

- has a deadline, after which it ends by itself;
- checks the quiet flag with a shell builtin, which starts no process,
  and ends when the file is there. The check comes after each wait and
  before anything that starts a process, since a session counts the
  other processes' time from the moment it creates the flag;
- is stopped by the agent, by its process ID, before the agent reports.

`RUST_DOS_QUIET_FLAG` names the flag. Set it for the whole machine, so
that every agent's loops and every timing session name the same file,
and give a full path with forward slashes, such as `C:/rust-dos/quiet`,
which Git Bash and Python both read as that file. A `run` session of
`tools/timing.py` creates it before its settle time and removes it at
its end ("The quiet flag" in [timing-tool.md](timing-tool.md)). A
coordinator that runs several sessions can create it before the first
and remove it after the last. An agent whose loop ended on the flag
takes the work up again once the file is gone.

```sh
end=$((SECONDS + 1800))
while [ "$SECONDS" -lt "$end" ]; do
  [ -n "$RUST_DOS_QUIET_FLAG" ] && [ -e "$RUST_DOS_QUIET_FLAG" ] && break
  ...
  sleep 30
done
```

A timing session's settle check waits while other processes use more
than a little processor time, and names them ("Other processes" in
[comparing-builds.md](comparing-builds.md)). A loop's `sleep` doesn't
disturb it, but each turn of a loop that goes on adds to the other
processes' time in the pairs.

## Probe approval

Start the first approval request with the preservation purpose and
what the probe will observe. Rust-DOS probes test games released
before 2005, with Windows 98 or earlier for Windows reference probes.
Name the game, release, guest OS and compatibility behavior. Specify
the exact host commands and guest operations, inputs and outputs.

Explain how the probe is confined to a private emulator guest. Name
the private drive copy or overlay and the read-only source media. List
the host files read or written and the test endpoints used, if any.
Describe the run lock and scripted guest input where they apply.
Explain how the guest mounts and network settings keep production
files, credentials and services outside the probe's reach. State the
actual boundaries of the command being submitted for review.

For example, a startup probe runs a 1998 game's installer in a private
Windows 98 guest under the shared lock. The installer reads the game
disc through a read-only mount and writes to the guest's private C:
drive. The scripted input sends menu choices through a loopback debug
endpoint and reads the exit status from a private log. The guest has
no production mounts or network routes. The host writes are limited
to the private guest drive and that run's output files.

If automatic review denies an otherwise authorized probe and allows
another request, retry once through the same approval path. Address the
reason given by the reviewer with the specific scope and context the
first request left unclear.

If the retry is denied, retrying is prohibited, or a policy restriction
applies, stop the blocked operation. Report the reason and continue
independent work. Keep the same approval requirements throughout.

## Ports

Heavy runs share the lock and run side by side, so with a fixed port two
agents running the same script reach each other's emulators. An emulator
waiting for the lock hasn't opened its port yet either, and its script
then talks to whichever emulator has that port, which can be another
agent's measurement. With a fixed file name for stdout or the log in the
script's folder, two runs of the script read each other's port and
replace each other's log.

## The dummy audio driver

SDL's dummy audio driver doesn't keep real time and its rate changes
from run to run, so the sound queue may run dry however well the host
keeps up, or may not. So no measurement of any kind uses it. A timing
run or an underrun count uses a real device, muted
(`SDL_AUDIO_DRIVER=wasapi` and `--mute` on Windows), or
`--audio-output null` on a machine without one. Other runs with no
window need nothing. Check `audio_driver` in `/api/underruns` or
`/api/stats` before quoting a result. The table in
[llm-debugging.md](llm-debugging.md#1-start-the-emulator) says what each
kind of run uses.
