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

Include other authorized build and temp roots on the constrained
volume. Check the project's slot listing for paths absent from the
environment. Use repeatable `--root PATH` arguments to measure known
outputs, including MSVC or CMake build directories. Use `--detail PATH`
to rank an output root's immediate children. These modes replace default
discovery. Increase `--depth` only for a promising candidate. Another
finished task's leftovers can be larger than the current task's, but a
recursive scan of every target or the whole volume can cost more time
than it saves.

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
