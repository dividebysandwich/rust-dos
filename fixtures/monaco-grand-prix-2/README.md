# Monaco Grand Prix Racing Simulation 2

## Release and setup

The French release of 1999 by Ubi Soft, sold with Packard Bell PCs: one
CD with a data track and 18 audio tracks, volume `MGPRS`, and
`MGPRS_V.EXE` of 7 May 1999, version unknown. No patch was looked for.
`files.json` has the XXH3-128 of the programs, the libraries and the
settings the setup wrote, and of the disc image's sheet and track.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay, after the disc's `SETUP.EXE` ran there with a Voodoo3: in
  French, the small installation it recommends, for 3dfx, in
  `C:\UBISOFT\MGPRS2`, with Indeo and the shortcuts.
- `--arg disc=FILE` is the disc's CUE sheet. The game looks for the disc
  when it starts, and ends with "Can't run without CD-ROM." when it
  isn't in a drive.

## Scene: race

    python fixtures/run.py fixtures/monaco-grand-prix-2/race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=CUE

- **What it runs:** `SETUPUBI.EXE -play RS2` from power-on, as the
  shortcut the setup makes does. Escape at 45 s ends the film, and
  clicks pick "1 joueur", "Facile", OK and "Go" for the first circuit,
  Australia. Escape at 98 s skips the drivers' names over the grid, and
  A, which accelerates, is held from 103 s. The car leads the race at
  118 s, and has run off at the first corner at 126 s, since nothing
  steers it.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE,
  `svga_voodoo3` (checked at every stop by `video.adapter`),
  `pentium_ii`, 128 MB. 100000 cycles, from 1999-01-01 12:00:00, with
  `audio_peak`.
- **What it reaches:** the check of KERNEL32's image that the game makes
  before it looks for its disc (#5729), and the built-in Glide.
- **Its plan has no waits:** the stops come at fixed times.
