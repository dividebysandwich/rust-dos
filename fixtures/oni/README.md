# Oni (2001)

## Release and setup

The version is unknown: it isn't checked beyond the hashes in
`files.json`. The scene runs an installed Oni from its disc image.
`--arg game=` is the folder that holds the installed
`PROGRAM FILES\ONI`, used as C: with an overlay, and `--arg disc=` is
the disc's cue sheet, mounted as a read-only CD-ROM on D:. `files.json`
checks `Oni.exe`, `binkw32.dll` and the disc image.

## Scene: training

    python fixtures/run.py fixtures/oni/training.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=INSTALLED --arg disc=CUE

- **What it runs:** `ONI.EXE` from power-on. At 90 s it clicks New Game
  on the main menu, and at 95 s Start in the dialog that asks. The
  training level (Chapter 00) is up from about 120 s, and Konoko stands
  in the first room from 180 s. W is held at 200 s (4 s) and 250 s
  (3 s), and the mouse moves 150 to the right at 230 s. Stops every 30 s
  to 90 s, at 95 s, then every 10 s to 300 s.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce,
  `pentium_ii`, 256 MB. The `toadforce` setup draws in software, as a
  deterministic run needs, and checks that at every stop. 200000
  cycles, from 2001-01-29 12:00:00.
- **What it reaches:** the game draws through the built-in OPENGL32 on
  the ToadForce: 10,205 frames by 300 s (`activity.frames_drawn`). It
  holds a file mapping open from the start, so each of its Win32 calls
  is one made with a mapping (`/api/stats` `win32_calls`): about 1.09
  million a second in the level (#2666).
- **Limits:** the room has no enemies, so this isn't the warehouse fight
  of #2663, though the game makes the same kind of OpenGL calls. Where
  the W presses take Konoko isn't checked beyond the pictures.

### Results

Main at 9be8f12d and #2666 at 8664b2a6 gave the same pictures, emulated
times, instruction counts and answers at all 23 stops. The instruction
count is 23,399,919,004 at 180 s and 47,259,139,701 at 300 s.

### Windows 98 SE pipe regression check (#4245)

The full training plan reaches nine failed KERNEL32.WriteFile calls
with INVALID_HANDLE_VALUE and a byte count pointer. At 30 seconds
the first picture already differs between 1ad5abebc and 1aa9c7792.
Both reach the same menu, start training and follow the same inputs.
The intro and moving parts of the room are at different points in
their animation.

Use the same arguments and setup as training with
`pipe-startup.plan.json` for just its first stop. To isolate the
difference, apply each patch separately to a clean 3ff8c06fd with
`git apply --unidiff-zero`, then build with
`cargo build --release --bin rust-dos`. These are comparison builds
only. Neither patch is in the emulator.

- `write-count.patch` restores the old failed WriteFile path. This
  leaves the branch picture and 3,719,047,995 instructions unchanged.
- `omit-export.patch` omits only the new KERNEL32 export registration.
  It restores main's picture and 3,722,973,542 instructions.

Each unmodified build repeats its own first stop. Registering CreatePipe
changes startup even in a program that never calls it. The comparison
does not identify the internal cause of that change in the game.
