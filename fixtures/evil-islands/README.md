# Evil Islands: Curse of the Lost Soul (2000)

## Release and setup

GOG's release, whose main menu shows version 1.06. `--arg game=DIR` is
the C: drive of the built-in Windows 98 SE, under an overlay, with the
game in `C:\EVIL`. The settings files that GOG's installer keeps in its
`gog-support` folder (`keyboard.ini`, `movie.ini` and the `lights*.ini`
files) are in `C:\EVIL\config`, where the game reads them: without them
the islands have no daylight. The game needs no registry keys and no
disc. `files.json` has the XXH3-128 of the program, its libraries and two
of the settings files.

## Scene: island

    python fixtures/run.py fixtures/evil-islands/island.plan.json \
        --setup toadforce-gl --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `GAME.EXE` from power-on. The main menu is up at
  30 s, where the plan clicks New Game, and at 33 s it accepts the
  difficulty shown (Normal). From 55 s it goes through the three pages of
  the tutorial, which pause the game. At 61 s the first island is up, and
  the plan moves the mouse and clicks at 61 and 65 s for the hero to get
  up and walk, until 71 s.
- **Setup:** `toadforce-gl.conf`, the `svga_toadforce` machine with
  OpenGL, which the plan checks at every stop, a Pentium II (the game
  needs MMX) and 128 MB. 100000 cycles, from 2000-11-01 12:00:00.
- **What it reaches:** Direct3D 7 at 800x600, and the game's cursor,
  which keeps the 32x32 pixels under it: DirectDraw blits out of the back
  buffer and the screen, for which the ToadForce reads back rows
  (714 reads of 32 rows by 71 s, `video.toadforce.host.read_back_rows` in
  `/api/status`).
- **Limits:** a short walk, no fight.

## Results

From bdfeb0382, on Windows. The pictures are those of an NVIDIA card;
their hashes hold there only.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 30000 | 30000000000 | 2784636114 | `5b19d7d1deeff35ac7c1f6e2b4434e60` | `77806c63f522dafbde8c2dbc23dfd486` |
| 33000 | 33003161760 | 2883008246 | `5e48a8b81caa49e24d8e096718c01643` | `ab847e68bd65d9a4fb2aa1892f0ef683` |
| 55000 | 55015830420 | 4551671888 | `e0e4482f36ade8743835120f54d97b6b` | `b213c6445900622ecf6dce28bfc98f35` |
| 57000 | 57000916560 | 4618248461 | `f075aafacbc9742c4c48d46c013d2b17` | `bb841d88ebbf1fd2111257d0fce2f9ad` |
| 59000 | 59000000000 | 4684047133 | `9b53f75cc1eb052d91e76a7a9268fc41` | `92bba917c1cc62854d6b9fdbedef2996` |
| 61000 | 61000000000 | 4871647923 | `083e087b5419d85c69c9ec2ae00b6909` | `596e7038cfb7d8c50e26348fbb79be93` |
| 63000 | 63000000000 | 5063277691 | `341359d6a0de0b6ca052ab48355db8f8` | `1e7be9fc4b9a122af929eecd2c360570` |
| 65000 | 65000000000 | 5257181455 | `da9b68ef4ccb4deabf70f4c358ab714f` | `d7f10730e1fc49e4005631a85e27769e` |
| 68000 | 68000000000 | 5543727743 | `95409b3dd32409b0fddd7da711b98ee0` | `8f182e006d402bc33b9876a10cdf93ac` |
| 71000 | 71000000000 | 5833343659 | `48aefd55a6defee0a840ec52ac522941` | `e61f8284cced1d6521e0b03a2a21cb47` |
