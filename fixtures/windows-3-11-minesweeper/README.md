# Minesweeper of Windows for Workgroups 3.11

## Release and setup

`WINMINE.EXE` of Windows for Workgroups 3.11, copied from its install.
It runs on the built-in Windows, with no Windows of its own.

- `--arg apps=DIR` is a folder holding `WINMINE.EXE`, whose XXH3-128 is
  in `files.json`. It is C: in the machine, with an overlay.

## Scene: board-timer

    python fixtures/run.py fixtures/windows-3-11-minesweeper/board-timer.plan.json \
        --setup win31 --exe RUST-DOS --work WORK --name NAME --arg apps=DIR

- **What it runs:** the plan types `WINMINE` and Enter at 5 s and
  clicks the top left square at 10 s. Shots at 10, 12, 16, 20 and 30 s.
- **What it reaches:** with `windows_shims=win31` (`win31.conf`), the
  `Win31Ticks` shim (#3703). Minesweeper calls GetCurrentTime once as it
  starts, the only clock it reads before it lays its mines, and its
  clock is a timer of 1000 ms (`USER.SetTimer(404, 1, 3E8, 0)`), which
  the first click starts. The log (`windows_call_log=collapsed`) shows
  `[W16]` `USER.GetCurrentTime`, then `[W32]` `KERNEL32.GetTickCount`.
- **Results**, main at 46dc4282e against #3703 at the commit that added
  this plan:
  - GetCurrentTime gives 5290 (14AAh) on main and 5272 (1498h) with the
    shim, 96 ticks of 54.925 ms, rounded down.
  - The board comes out different from 12 s on, as its mines are laid
    from that time.
  - At 30 s the timer shows 21 on main and 20 with the shim: its timer
    comes every 1043 or 1044 ms with the shim, as on Windows for
    Workgroups 3.11 (`fixtures/probe-win16-ticks/`), and every 1000 ms
    on main.
  - The stop at 10 s draws the same on both.
