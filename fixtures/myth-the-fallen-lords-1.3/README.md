# Myth: The Fallen Lords 1.3

## Release and setup

The CD release of 1997, installed from the disc on the built-in Windows
98 SE and patched with Bungie's official 1.3 patch, its last. The main menu
shows "v1.3". The scenes of Project Magma's unofficial 1.5 are in
[`myth-the-fallen-lords`](../myth-the-fallen-lords/README.md).

- `--arg game=DIR` is that install: the folder that was C: in the machine,
  with `PROGRAM FILES\MYTH_TFL`, `WINDOWS` and `REGISTRY.REG`. It is C: with
  an overlay, so a run changes nothing in it.
- `--arg disc=FILE` is the disc's cue sheet, with its bin file next to it.
  It is D:, a CD drive. The films are read from the disc.

`files.json` lists the same files as 1.5's list where 1.3 has them, and the
files that the game writes on its first start, which must not be there.

## Scene: crows-bridge-3dfx

    python fixtures/run.py fixtures/myth-the-fallen-lords-1.3/crows-bridge-3dfx.plan.json --setup voodoo3 --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** `MYTH_TFL.EXE` from power-on, through the logos and the
  intro film, which a click at 60 s ends. The plan waits for the main
  menu's picture and starts a new game. A click ends the briefing 55 s after
  the menu, the first mission's film plays, and the mission, Crow's Bridge,
  is on the screen from 95 to 130 s after the menu. At 120 s the view moves
  back, to the trees south of the bridge.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE with its desktop of
  800x600, `pentium_ii`, 128 MB, a Voodoo 3 drawn by the CPU, and no game
  fix (`game_fixes=none`). The game takes its 3Dfx mode by itself on this
  card. 112500 cycles, from 1995-04-11 12:34:56.
- **What it shows:** the ground with its light, the units' shadows, the
  panel at the top and the map are all there, without a game fix. It is the
  picture that `myth-tfl-15-3dfx` gives back to 1.5.
- **Limits:** the units take no orders.

Results with this fix's commit 3460e7d90. The CPU draws the pictures, so
they repeat on other hosts:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 30000 | 3099371863 | `205216534317c1f8d0f79fc21ec9d7e6` | 24753 |
| 60000 | 6250036164 | `40e3e94ede3d7724a1f44bb85f81e76d` | 19746 |
| menu+2000 | 6483957574 | `b5d696811f0834e5679f1033ab1988d2` | 10674 |
| menu+55000 | 11789974656 | `b14e6b391490b16977a22a0391952d8f` | 17061 |
| menu+95000 | 15793082255 | `e9d1f2f90df4495a6ec2da6423303c6f` | 19321 |
| menu+110000 | 17328845223 | `137c4730e57c6159c1e0dd7b2cfc87ef` | 1038 |
| menu+120000 | 18386712070 | `4f073130a1c4df15a9215206bcdb20c2` | 1462 |
| menu+130000 | 19284498819 | `8b7cc1905bef14fd0e6aa4879c909f6e` | 842 |

| Wait | Emulated time (ns) | Instructions |
|---|---|---|
| menu | 60120801701 | 6260471659 |
