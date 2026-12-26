---
name: build-space-cleanup
description: >-
  Find reclaimable build and test output when a build volume is low
  on space, before moving builds to slower storage. Also use to report
  stale build and test leftovers without deleting them.
---

# Reclaim build space

Measure free space on the volume that will hold the build. Use
`Get-PSDrive -Name C` for C: in PowerShell, or run `df -Pk` with the
existing parent of the build directory on Linux or macOS. Follow
[Target slots](../../../docs/cargo-targets.md#target-slots) for the
Windows C: threshold and when D: is an option.

## Check one slot after a merge

Once the merged pull request's local jobs have ended, the slot holder
checks the idle slot for superseded output from that work. Use the build
logs or handoff notes to identify the relevant profiles and artifacts.
Look for replaced test executables and their symbols, superseded local
crate outputs, and old incremental directories whose replacement is
known. Age or size alone does not establish a replacement or ownership.

Verify the candidates as below. Keep reusable dependency caches,
current build outputs, and files needed for a follow-up or replay. If an
artifact came from another worktree and its use is unclear, leave it
for that worktree's owner to verify.

Keep the check to the relevant output in that slot. Before handing off
a large slot, use the bounded scanner's `--detail PATH` on that slot if
the handoff needs a fuller inventory. Use the cross-task inventory
below when the preferred build volume is low.

## Inventory across tasks

Run the read-only scanner from the repository root with Python 3.

```sh
python -I .agents/skills/build-space-cleanup/scripts/scan.py
```

The default scan checks Cargo outputs in the repository's worktrees,
configured target and slot paths, and Rust-DOS test leftovers in the
system temp directory. It ranks candidates by logical bytes observed
within a bounded depth. Treat those sizes as lower bounds, especially
for nested output. A size says nothing about whether removal is safe.

Check dedicated build-output roots on the constrained volume even when
the default scan finds nothing. Use the project's slot listing and task
records to locate those roots. Run `--detail PATH` on a dedicated output
root, such as a directory containing slots and per-task build folders.
This ranks its immediate children, including abandoned per-task folders
that a slot listing will miss. Use repeatable `--root PATH` arguments
for other known outputs, including MSVC or CMake build directories.
These modes replace default discovery. Pass paths without `..`.
Increase `--depth` only for a promising candidate. Avoid scanning every
target recursively or scanning the whole volume.

## Verify the candidates

Check the run lock when the project uses one, slot ownership, and
running build, emulator, or test processes. Check any handoff notes for
the candidate. Recheck close to removal because another worker can
start using a directory after the scan.

Reclaim rebuildable artifacts from completed work only when their
removal is authorized. For a temporary test artifact, confirm its
producer has ended and nothing still needs the file. Keep reusable
target slots, active outputs, source trees, retained comparison builds,
and private game data or evidence. If ownership or current use is
unclear, leave the item and move to another candidate.

Resolve each selected path and verify it is within the intended
artifact directory before removal. Delete only the checked paths, in
the same shell. Avoid wildcard removal or following directory links out
of the artifact root. If access is denied, leave the item and report
the block.

## Recheck the volume

Measure the free space again after cleanup. Stop reclaiming once there
is room for the build. If the preferred volume still falls short, use
the configured fallback if authorized. Report before and after free
space, what was reclaimed, and the reason for any fallback. In
report-only mode, list the checked candidates and leave them on disk.
