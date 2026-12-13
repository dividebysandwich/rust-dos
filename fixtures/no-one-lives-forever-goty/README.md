# The Operative: No One Lives Forever, Game of the Year Edition (2001)

Version 1.004, the last patch, as the GOTY discs ship it, installed from
disc 1 with the game's own setup (Normal install, no DirectX) on the
built-in Windows 98 SE. `NOLF.EXE` is the SafeDisc launcher, and it asks
for disc 2 when it starts the game. `files.json` has the XXH3-128 of the
launcher, the game and both discs.

- `--arg game=DIR` is the C: drive: Windows' files and the game, under
  an overlay.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the discs' CUE sheets,
  D: with disc 1 in first.

## Scene: menu-1600

    python fixtures/run.py fixtures/no-one-lives-forever-goty/menu-1600.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE --arg disc2=FILE

- `toadforce.conf`: `svga_toadforce`, 128 MB, starts `NOLF.EXE`. 200000
  cycles from 2001-11-01 12:00:00.
- The launcher's Display Settings at 20 to 29 s picks 1600 x 1200 x 32
  (Home in the resolution list). Play at 31 s, disc 2 at 40 s, the
  performance settings at 60 s, Escape through the three intro films at
  80, 83 and 86 s. The main menu is on screen at 1600x1200 from 92 s to
  the last stop at 100 s.
- What it reaches: the menu's 640x480 picture in the middle of a
  1600x1200 screen that the game fills a dword at a time each frame,
  CPU writes to the ToadForce's linear frame buffer.
