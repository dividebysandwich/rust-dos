# Sanity: Aiken's Artifact (2000)

## Release and setup

The CD, as a BIN/CUE image, version 1.0 (the version the main menu
shows). The game is installed from the CD with its own setup (Full) in
the built-in Windows 98 SE. `files.json` has the XXH3-128 of
`sanity.exe` and of the cue sheet and BIN file.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and the game installed in
  `C:\Program Files\Fox\Sanity`.
- `--arg disc=CUE` is the cue sheet, given to the read-only CD-ROM
  drive D:.

## Scene: main-menu

    python fixtures/run.py fixtures/sanity-aikens-artifact/main-menu.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** the launcher, `lithtech\sanity.exe`, from
  `[autoexec]`. The launcher is up at 10 s, where the plan clicks
  Launch Sanity. The detail dialog follows, and the plan picks Medium
  at 15 s. The game's logos and intro films play, and the main menu,
  with its music, is up by 85 s. The last stop is at 95 s.
- **What it covers:** DirectMusic as the game starts its music:
  DMIME's performance, DMUSIC's CreatePort and Activate, the port's
  IKsControl, through which it sets the Waves reverb, and the style and
  segments it plays in the menu. Its `[W32]` log lines show the calls,
  and `/api/status`'s `audio.midi_voices` the voices playing (46 at
  95 s).
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium II and 64 MB, 200000 cycles, start time 2000-12-01 12:00:00,
  and no sound output (`audio_output=null`).
