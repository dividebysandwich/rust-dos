# Rowan's Battle of Britain (2001)

## Release and setup

Rowan's Battle of Britain, the USA Empire Interactive CD (readme 1.00,
`BOB.EXE` 1.0.0.1). It is installed on the built-in Windows 98 SE from
the disc with the default InstallShield destination,
`C:\Program Files\Rowan Software\Battle Of Britain`, declining DirectX
7.0. No later official patch for this release is known.

`files.json` has the XXH3-128 of `BOB.EXE`, the English text DLL
`boblang.dll`, which holds the dialogs, and the disc image.

- `--arg installed=DIR` is the installed C: drive's folder, with
  `Program Files` and `WINDOWS` in it. The run writes to an overlay, so
  the folder doesn't change.
- `--arg disc=FILE` is the CD's CUE sheet, with its BIN file beside it
  and no subchannel file, which is D:.

## Scene: replay-dialog

    python fixtures/run.py fixtures/battle-of-britain/replay-dialog.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `BOB.EXE` from power-on, on a Voodoo3 at 200000
  cycles. At 36 s a click skips the intro film, at 40 s the plan picks
  Quick Shots, at 46 s Fly takes the first one (Basic Training,
  Take-off), and at 70 s Fly on the briefing starts it. At 110 s, in
  the cockpit, Alt+X ends the mission, and at 125 s the plan clicks
  Replay on the Combat Report, and at 130 s Back.
- **Shots:** the intro (30 and 36 s), the main menu, Quick Shots, the
  briefing, the cockpit, the Combat Report, after Replay (130 s) and
  after Back (134 s).
- **What it shows:** Replay opens a message box, "No footage recorded",
  that the game lays out by the display's DPI from the registry. With
  no `DPILogicalX` it is 0 by 0 pixels and can't be seen, and the
  screen ignores clicks until Enter or Esc closes it (#3755). The
  briefing's columns are laid out the same way: with no DPI the Unit
  and Aircraft columns overlap.
