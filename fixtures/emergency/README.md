# Emergency: Fighters for Life

The English CD of 1998.

## Setup

- `disc` is the CUE sheet of the disc, with its raw BIN beside it.
- `installed` is C: from the built-in Windows 98 SE. Start with an empty
  writable folder and run the disc's setup, with the folder it suggests,
  `C:\Emergency`. Don't save a game there: the plan's Load window is empty.
  The plan uses an overlay on this folder.

## The first mission

    python fixtures/run.py fixtures/emergency/mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

The plan ends the opening film and the mission's film, reads the mission's
description on the map, looks at the accident, opens the options and the
Load window, scrolls and goes back to the map. The game draws in 2D through
DirectDraw, 640x480 for the films and 800x600 for the rest, and prints its
tips with GDI. It reads the mouse about 20 times a second, so the plan
holds a button for 150 ms.
