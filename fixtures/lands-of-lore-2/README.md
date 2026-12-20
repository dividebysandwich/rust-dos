# Lands of Lore: Guardians of Destiny

## Release and setup

Westwood's Lands of Lore: Guardians of Destiny (1997), installed. The
version is unknown. `files.json` has the XXH3-128 of the files the
scene runs.

- `--arg game=DIR` is the installed game's folder, E:. Its `SETUP.EXE`
  is a Windows 3.1 program (an NE file) whose DOS stub, 36 KB of Borland
  C++, is the game's DOS setup: on plain DOS it runs and looks for the
  game's CD.
- `--arg c=DIR` is an empty folder, C:, which the run writes to through
  an overlay.

## Scene: dos-setup

    python fixtures/run.py fixtures/lands-of-lore-2/dos-setup.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg c=DIR --arg game=DIR

- **What it runs:** `SETUP` typed at E:'s prompt from `[autoexec]`.
  `svga.conf` has no `builtin_windows` line, so each build runs it with its
  own default. With `builtin_windows=auto` (#3781) a Windows program whose
  stub is a program of its own runs that stub, as on plain DOS, so the scene
  is the same with `builtin_windows=false` and `builtin_windows=auto`.
- **Stops:** 3 and 8 s, a picture each, with `program`, `cpu_mode` and
  `last_exit` from `/api/status`. No input.
- **Results:** the DOS setup prints "Unable to load Language file from
  CD-ROM disc #1." and ends with exit code 0, at the prompt by 8 s: main
  b1e3aeac3 (`builtin_windows=false`) and #3781 at a5fc54beb
  (`builtin_windows=auto`) draw the same at both stops.
