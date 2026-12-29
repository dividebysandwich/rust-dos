# JumpStart Typing

## Release and setup

JumpStart Typing for ages 7 to 10 (Knowledge Adventure), version 1.2.1c,
the English CD as an ISO image. No patch for it was found. `files.json`
has the XXH3-128 of the image and of the game's program.

- `--arg game=DIR` is C:: the game as the CD's
  `SUPPORT\SETUP\SETUP.EXE` installs it (Express) on the built-in
  Windows 98 SE, in `C:\Program Files\JumpStart\JumpStart Typing`, with
  QuickTime 5.0.2. The game ends without QuickTime 5, and this image has
  no installer for it, so Apple's came from another game's CD.
- `--arg disc=FILE` is the CD's image, which is D:.

## Scene: sign-in

    python fixtures/run.py fixtures/jumpstart-typing/sign-in.plan.json \
        --setup win98se --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts the game, whose two QuickTime
  films play. The plan waits until the game has opened MCI's sequencer
  for the sign-in screen, types a name 10 s later, clicks Enter 14 s
  later, and takes its last picture 45 s later.
- **Setup:** `win98se` is the built-in Windows 98 SE on the default card,
  `svga` (checked at every stop), a Pentium II with 64 MB, no window, C:
  with an overlay, 100000 cycles from 2002-07-01 12:00:00.
- **What it reaches:** QuickTime's films, MCI_OPEN of the sequencer with
  an empty file name, the game's sprites over an 8-bit picture and its
  speech through DirectSound. Before #5680 was fixed, the sign-in screen
  hung: the pictures `sign-in`, `name`, `arena` and `intro` show it with
  no name typed. With the fix `name` has the name, and `arena` and
  `intro` show the scenes after it.
