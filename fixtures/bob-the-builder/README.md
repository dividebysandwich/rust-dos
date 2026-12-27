# Bob the Builder

This scene uses BBC Multimedia's original CD of Can We Fix It? with
volume label 011003_1149. The game version is unknown. No patches were
applied.

## Setup

- `disc` is the CUE sheet with the Mode 2 BIN alongside it. The launcher
  and the game it starts run from the disc.
- `installed` is C: from the built-in Windows 98 SE. Start with an empty
  writable folder. Run `STARTBTB.EXE` from D: and install to the default
  location. Accept the ActiveX and Windows Media Player installs and
  decline DirectX 7. The plan uses an overlay on this folder.

## Office

    python fixtures/run.py fixtures/bob-the-builder/office.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

This runs the CD launcher with a Pentium II, Voodoo3, 800x600 desktop
and 150000 cycles. It clicks Start at 5 s, lets the opening films play,
moves the wrench up to the yellow button over the office monitor at
90 s and clicks at 91 s.

On 1ad5abebc the launcher starts the game and waits. The game requests
exclusive foreground mouse input before showing its window. The second
`DINPUT.DID_Acquire` fails with 80070005 and the wrench stays put. The
office picture at 90 s hashes to `8db2f04f46689405bf16808dd5fecb5a`.
The player is still in the office at 98 s. On a working build both
acquisitions succeed and the mouse selects an activity.

## The bridge

    python fixtures/run.py fixtures/bob-the-builder/bridge.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

`bridge.plan.json` goes on from the office: it opens "Can We Build It?"
at 91 s and starts "Knock it down" with the crane at 106 s. The hills
behind the bridge are an 8-bit picture whose background, 4, 4, 4, has to
become black at 16 bits a pixel, as on Windows 98, so that the game
leaves it out. The sky then reaches the hills. A black strip over them is
the fault of issue 5034.
