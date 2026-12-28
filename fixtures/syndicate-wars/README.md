# Syndicate Wars

## Release and setup

The scene runs the Windows version from the Japanese CD (1997), with the
game installed. It takes two arguments:

- `--arg disc=CUE` is the CD's `.cue` file, beside its four track files.
  `files.json` has the XXH3-128 of each. It is D: in the machine, a
  CD-ROM drive.
- `--arg game=DIR` is the C: drive after the CD's setup ran with its
  default choices (`C:\GAMES\SYNWARS`), with an overlay. `files.json`
  has the XXH3-128 of `SYNWARSW.EXE`.

## Scene: quit

    python fixtures/run.py fixtures/syndicate-wars/quit.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** `SYNWARSW.EXE`. Escape at 35 s ends the opening
  film, and the plan chooses the menu's last entry, which leaves the
  game, at 46 s. The stops from 46.5 s to 50 s follow the way out.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE with the
  Japanese locale on `svga_voodoo3` (checked at every stop), a
  Pentium II, 64 MB and a Sound Blaster 16. 150000 cycles, from
  1997-11-01 12:00:00.
- **What it reaches:** on its way out the game waits for a thread to end
  in a loop of `GetExitCodeThread` alone. `/api/status`'s `shell_idle`
  shows when the prompt is back. The other named answers are
  `/api/stats`'s `instructions`, `idle_skip.skipped` and
  `idle_skip.proofs`.
- **Limits:** the card's 3D part isn't used. Audio goes to the null
  output, so only the audio peak at each stop is compared.
