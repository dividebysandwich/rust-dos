# Jane's F/A-18 Simulator

## Release and setup

The US CD (English and German), as a redump BIN/CUE image, which keeps
the disc's SafeDisc record. The game is installed from it in the
built-in Windows 98 SE (English, Full) and updated to 1.01F with Jane's
official patch `F18UPD01.EXE`.

The scene takes two arguments:

- `--arg installed=DIR` is the installed and patched folder. It holds
  `Program Files`, and the `WINDOWS` folder and `REGISTRY.REG` that the
  setup left. It is C: in the machine, with an overlay, so a run
  changes nothing in it.
- `--arg disc=FILE` is the CUE sheet of the CD image, D: in the
  machine. The game checks it at start.

`files.json` has the XXH3-128 of 1.01F's `F18.EXE`, `F18.ICD` and
`WRAPPER.DLL`, and of the CUE sheet and its BIN file.

## Scene: instant-action

    python fixtures/run.py fixtures/janes-fa18/instant-action.plan.json \
        --setup windows --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `F18.EXE` from power-on. The main menu is up at
  120 s, where the plan moves the pointer over Instant Action and clicks
  it at 122 s. At 140 s the Instant Action screen is up, and the plan
  clicks the globe's right arrow to fly. At 175 s the flight shows its
  first view, and the plan presses F8 (chase view), shown at 180 s.
- **Setup:** `windows.conf`, the built-in Windows 98 SE on
  `svga_voodoo3` (checked at every stop), a Pentium II and 256 MB.
  150000 cycles, from 1999-06-01 12:00:00. Deterministic runs draw the
  Voodoo 3's 3D in software.
- **What it reaches:** the Instant Action screen, which ended the game
  with a page fault in DDRAW before #3665, and the flight. The first
  view of the flight is the virtual cockpit, which showed the blue haze
  of #3672 before the game fix `janes-fa18-hat-without-joystick`: with
  it, the cockpit and the world ahead.
- **Limits:** one mission, no input in the flight but the view key.
