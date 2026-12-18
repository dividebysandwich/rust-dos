# Omikron: The Nomad Soul (1999)

The CD release (Quantic Dream / Eidos) on three discs, installed on the
built-in Windows 98 SE. Its version is unknown; the files the scene
depends on are in `files.json`.

## Setup

- `game`: the installed C: drive's folder, with `PROGRAM FILES\EIDOS
  INTERACTIVE\QUANTIC DREAM\OMIKRON THE NOMAD SOUL`, `WINDOWS` and
  `REGISTRY.REG` at its top, and no saved games. Mounted as C: with an
  overlay.
- `disc1`, `disc2`, `disc3`: the three discs' CUE sheets, each naming its
  `.B6I` beside it. D: is a list of them, disc 2 first: it holds the
  films the game plays as it starts, and the scene needs no other.

## alley: from power-on to Kay'l's dialogue and the first alley

`alley.plan.json` with `voodoo3.conf` (Voodoo3, drawn in software in
the deterministic run, Pentium II, 256 MB, the built-in Windows 98 SE),
150000 cycles. The autoexec starts `RUNTIME.EXE`.

    python fixtures/run.py fixtures/omikron/alley.plan.json --setup voodoo3
      --exe EXE --work DIR --name NAME --arg game=C_FOLDER
      --arg disc1=CUE1 --arg disc2=CUE2 --arg disc3=CUE3

- **logo** and **intro**: each a wait for the return from the call of
  the film graph's `Run` at `0048F723`, which starts a film: the Eidos
  logo (at 12.5 s on eea69e45d), then the intro (38.9 s). 3 s into each,
  a shot and Escape.
- **menu**: a wait for the return from the first colour-keyed blit at
  `004811EC`, the main menu's first frame (47.1 s). 3 s later, Enter on
  New game.
- **name**: a wait for the name screen's text at `0047A668` (50.2 s).
  2 s later, "k", Enter and Enter (the name, then Confirm).
- **kayl**: a wait for the return from the first 3D draw at
  `0046163C`, the start of Kay'l's scene (53.3 s). At `kayl` (+45 s)
  Kay'l speaks his first line, and from there the plan presses Enter
  every 3 s to +150 s, through his dialogue, the crossing into Omikron
  and the first scene in the alley (the attacker, the police robot),
  with a shot every 15 s (`k060` to `k150`). The dialogue waits for a
  key at each line, so the presses come at fixed times after the wait;
  a press with no line to skip does nothing. By +135 s the player has
  control in the alley. At `alley` (+160 s) the plan holds Up for 3 s,
  and at `walked` (+165 s) the player has walked forward.

The waits for addresses are kept short: while one is pending, the
machine runs without the recompiler, which slows the run. That is why
the alley has no wait of its own.

Results of main eea69e45d at the stops with a shot (`compare.py
--table`):

| Stop | Instructions | Picture |
|---|---|---|
| logo+3000 | 1,483,884,581 | `0e88f77b9abd0ae2b6559ea157efbac7` |
| intro+3000 | 1,495,585,846 | `9c16dc1a5c05d7fe0d899c7b4dafa130` |
| menu+3000 | 1,785,521,023 | `fc0180c2b28bf9fc894c0fac268feb5a` |
| name+2000 | 1,986,309,789 | `6ab885d2d7f16366b945f2dd2f770dd7` |
| kayl+45000 | 5,212,747,432 | `43aed27c91992b0771b5685c1125298d` |
| kayl+60000 | 6,114,912,339 | `b7d40e2d887095c31612e207376ea2c1` |
| kayl+75000 | 6,976,101,214 | `409f18edd18d812f2a54473a3cc82097` |
| kayl+90000 | 8,204,515,937 | `ef05ee1bf8a4f3e35f81047d1d9d2235` |
| kayl+105000 | 9,383,775,008 | `31afc93b9b83ac46bedeb82085f5164b` |
| kayl+120000 | 10,925,881,884 | `c9f6d12c7e92cc21f1b694f7420f3dcd` |
| kayl+135000 | 12,202,841,242 | `6f30d6f1bf56ea52c5893ee1b9cda610` |
| kayl+150000 | 13,250,283,205 | `f228c11e97c0b7cdf6642847a3e6f5ce` |
| kayl+160000 | 13,916,484,980 | `0edb44fe20369bc26654256c735e8bd7` |
| kayl+165000 | 14,235,513,145 | `4fe98e2f246eaf4c0fa3bf3ef6a8626e` |
