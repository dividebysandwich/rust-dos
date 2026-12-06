# Commandos 3 - Destination Berlin (2003)

## Release and setup

The GOG release, version 1.42, run with the game's own
`Commandos3.exe` and none of GOG's wrapper DLLs (its `d3d8.dll`, which
passes Direct3D 8 on to Direct3D 9, is left out). The game draws
through the built-in Windows 98 SE's Direct3D 8. `files.json` has the
XXH3-128 of the program, its Bink and Ogg libraries and its three data
packs. The disc release has a SecuROM check that the built-in Windows
can't run yet (#3300).

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files, and the GOG release's files in
  `C:\Program Files\Eidos\Pyro Studios\Commandos 3 - Destination
  Berlin`. The registry has the game's key
  `HKEY_LOCAL_MACHINE\Software\Pyro\Comm3\3.0` with `DirCD` set to
  `C:\` and `Version` to `142`, as the disc's setup would write them.

## Scene: menu

    python fixtures/run.py fixtures/commandos-3/menu.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --limit 1500

- **What it runs:** `COMMANDOS3.EXE` from `[autoexec]`, with no input.
  The intro films play and the main menu is up by 50 s. Stops every
  10 s from 10 s to 180 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium III, 256 MB, the built-in Windows 98 SE. The ToadForce draws
  with OpenGL, which the plan checks at each stop. 600000 cycles, from
  2003-10-20 12:00:00.
- **What it reaches:** the films through Bink and the menu through
  Direct3D 8.
- **Limits:** it doesn't start a mission.

## Scene: tutorial

    python fixtures/run.py fixtures/commandos-3/tutorial.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --limit 2400

- **What it runs:** as `menu` to the main menu, then clicks Single
  Player at 60 s, Select Campaign at 70 s, Tutorial at 80 s and Start
  Game at 90 s. The tutorial's first room is up by 110 s with its
  welcome text, and its orders show from 120 s. The plan leaves the
  game running there to 250 s. Stops at 30, 60, 70, 80 and 90 s, then
  every 10 s from 110 s to 250 s.
- **Setup:** as `menu`.
- **What it reaches:** the tutorial's 3D room, drawn through Direct3D
  8, which applies state blocks (ApplyStateBlock) many times a frame
  and clears every frame.
- **Limits:** no unit is moved.

## Probe builds

`probe-copies-main.patch` (on dbd336288) and `probe-copies-branch.patch`
(on b9c656861) are for #3301's count of copies, and aren't for merging.
Each gives the Direct3D 8/9 device and the inner (Direct3D 7) device a
field whose `Clone` counts a copy, and prints the counts to the
emulator's output (`output.txt` in a run's folder): main's every
10,000th copy, with state blocks counted too, the branch's each of its
first 16 copies and then every 1,000th. Make the patch's build as any
other, and play the tutorial plan with it.

## Results

Each table gives the emulated time, the instruction count, and the
XXH3-128 of the picture and of the named answers at each stop.

### menu
