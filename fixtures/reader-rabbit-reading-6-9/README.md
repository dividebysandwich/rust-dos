# Reader Rabbit's Reading: Ages 6-9

## Release and setup

The scene runs the setup of the CD (The Learning Company, 1999; the
game's menu says version 2.0), with the game installed. It takes two
arguments:

- `--arg disc=FILE` is an `.iso` of the CD. Its XXH3-128 is in
  `files.json`. It is D: in the machine, a CD-ROM drive.
- `--arg game=DIR` is the C: drive after that setup ran with its default
  choices, with an overlay. `files.json` has the XXH3-128 of
  `irj2w32.exe`.

## Scene: register-later

    python fixtures/run.py \
        fixtures/reader-rabbit-reading-6-9/register-later.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `D:\SETUP.EXE`, which opens the registration
  program's dialog and waits for that program to end. The plan clicks
  "Register Later" at 20 s, and the setup shows the game's menu.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE on
  `svga_voodoo3` (checked at every stop), a Pentium II, 128 MB and a
  Sound Blaster 16. 150000 cycles, from 1997-11-01 12:00:00.
- **What it reaches:** the setup's wait loop, which asks
  `GetExitCodeProcess` and `PeekMessageA` in turn while the dialog is
  open. The named answers are `/api/stats`'s `instructions`,
  `idle_skip.skipped` and `idle_skip.proofs`, and `/api/status`'s
  `shell_idle`.
- **Limits:** audio goes to the null output, so only the audio peak at
  each stop is compared.
