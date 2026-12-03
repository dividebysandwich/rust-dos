# The Sims (CD)

## Release and setup

The release is the US CD (Rev 1, English and Spanish), with no patch.
`Sims.exe` is its SafeDisc loader and `Sims.icd` the game, and
`files.json` has their XXH3-128 with those of the disc's CUE sheet and
its one track.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and the game as the disc's own setup
  installed it to `C:\Program Files\Maxis\The Sims`, with Windows Media
  Player 6.4 from the same setup.
- `--arg disc=FILE` is the disc's CUE sheet, which is D:. The game
  checks for it at its start.

## Scene: live

    python fixtures/run.py fixtures/the-sims/live.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `SIMS.EXE` from `[autoexec]`. The game loads to its
  title screen by 120 s and opens the neighbourhood by 170 s. At 175 s
  the plan clicks the Goths' house, which loads by 220 s, and "3" at
  225 s sets the fastest speed. The day's notices (the car pool at
  7:00, the school bus, a skill point) stop the clock until their OK is
  clicked: the plan clicks it at 230, 240 and 250 s. From 255 s the
  Sims go on with their day, with more notices on the way, to the last
  stop at 315 s.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine, 128 MB,
  the built-in Windows 98 SE. The plan takes the ToadForce's software
  renderer with no OpenGL window. 200000 cycles, from 2000-02-04
  12:00:00.
- **What it reaches:** the game draws everything on the processor into
  a system-memory surface at 800x600 in 16 bits a pixel, its Sims with
  Direct3D's RGB software device (`IDirect3D3_CreateDevice` with the
  RGB device's GUID), and blits that surface to the back buffer of a
  flipping primary, so the card shows a VESA mode and flips its pages
  once a frame. `video.scanout` is `{"bpp": 16, "device": "vga"}` and
  `video.toadforce.commands` counts no draws at every stop after the
  lot loads; at 315 s, 12,236 flips and 37,628 blits.
- **Why the RGB device:** the game lists the HAL device and passes it
  over. Its `-3dhardware` option would choose the HAL, but the retail
  game takes only the options of a fixed list, and that one isn't on
  it, so the game draws its Sims in software on any card.
- **Limits:** one day's morning on one lot, at the fastest speed, with
  the camera still. Nothing is bought or built.
