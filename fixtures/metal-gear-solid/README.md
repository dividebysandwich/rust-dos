# Metal Gear Solid (PC, 2000)

## Release and setup

Metal Gear Solid for Windows, published by Microsoft in 2000, the US
release on two CDs. Disc 2 is for VR Missions (`MGSVR.EXE`) and the second
half of the game. No patch from the publisher was found.

`files.json` and the scenes' own lists have the XXH3-128 of each disc's
CUE sheet and BIN file, and of the installed files a scene runs.

- `--arg empty=DIR` is an empty folder, C: for the setup scene. The run
  writes to an overlay, so the folder doesn't change.
- `--arg game=DIR` is C: after the setup scene, for the other two: its
  overlay's files, with the game in `Program Files\Metal Gear Solid`.
  The game must not have run yet, so `mgsvideo.cfg` isn't there and the
  license page comes up.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the CUE sheets of the
  discs, each with its BIN file beside it.

All scenes run on the built-in Windows 98 SE.

## Scene: setup

    python fixtures/run.py fixtures/metal-gear-solid/setup.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** the disc's menu from power-on, with a Voodoo3 at
  150000 cycles. The plan clicks Install and keeps what the setup offers:
  the Minimum installation, the default folder, the shortcuts and the
  readme. Then it finishes the setup and opens the disc's menu again.
- **Shots:** each page of the setup, the readme, the last page and the
  disc's menu after it.
- **What it shows:** the setup opens `README.RTF` by its file type once
  the files are copied. With nothing that opens an `.rtf` file it goes to
  the message for the error (#4048), and crashed there when the system
  had no text for it (#4397). Then most of the game's registry key is
  missing, and the menu offers only to install the game again. Where both
  work, the last page says that the game is installed, and the menu
  offers Play MGS.

## Scene: title

    python fixtures/run.py fixtures/metal-gear-solid/title.plan.json \
        --setup verite --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE

- **What it runs:** the installed game from the prompt, with a Vérité at
  200000 cycles. The plan accepts the license, closes the notice that the
  card lacks what the game needs, so that it draws with its software
  renderer, and skips the first film.
- **What it shows:** the title screen at 16 bits a pixel. Where the
  display driver ignores the Vérité's byte order, each pair of
  neighbouring pixels is swapped (#4423): the message's text is hard to
  read and the title's slanted lines are jagged.

## Scene: vr-alert

    python fixtures/run.py fixtures/metal-gear-solid/vr-alert.plan.json \
        --setup s3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc2=FILE

- **What it runs:** VR Missions with the software renderer, with an S3
  card at 200000 cycles: Sneaking Mode, No Weapon, Practice, level 1.
  Snake runs into the corridor, where the guard sees him.
- **Shots:** each menu page, then the level from 89 s on. The guard sees
  Snake at 93 s and shoots.
- **What it shows:** the renderer writes the first pixels of a shot's
  streak into the row in front of its picture when the line comes in at
  the top. Where that memory can't be written, the game ends with a page
  fault and the prompt is back at 94 s (#4418). Where it can, the mission
  ends with the game's own message.
