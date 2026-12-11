# Formula 1 (1997)

## Release and setup

Formula 1 (Psygnosis, developed by Bizarre Creations), the USA CD with
the Windows 95 version (Glide and software rendering). Its version is
unknown: `f1win.exe` has no version resource. Installed on the built-in
Windows 98 SE with the disc's SETUP (defaults, English) to
`C:\Program Files\Formula1`. SETUP offered ActiveMovie, whose own setup
said the system's was newer. No later official patch is known for this
release.

- `--arg installed=DIR` is the folder the game is installed in: C: in
  the machine, with `Program Files\Formula1` in it. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the disc image's CUE sheet, with its 13 tracks
  beside it, which is D:.

`files.json` has the XXH3-128 of `f1win.exe`, the CUE sheet and the
disc's tracks. Nothing else in the install is hashed, the registry that
SETUP wrote included, so another install can give other results.

## Scene: title-menu

    python fixtures/run.py fixtures/formula-1/title-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** `f1win.exe` from `[autoexec]`. The intro film plays
  through DirectShow in the game's maximized window (stops at 30 and
  40 s). Esc at 40 s ends it, and the title screen shows (46 and 50 s).
  Enter at 50 s goes on to the game select menu (60 and 75 s). By 85 s
  the menu's idle timer has started the demo, which is loading.
- **Setup:** `voodoo3.conf`, the `svga_voodoo3` machine with a Pentium
  II, 64 MB and the built-in Windows 98 SE, the installed folder as C:
  with an overlay and the disc as a CD-ROM on D:. 150000 cycles, from
  1997-12-01 12:00:00. At each stop the plan checks that the machine's
  card is the Voodoo3 (`video.adapter`), which doesn't show that the
  card draws: its flips (`activity.flips`) stay at 0 through the film
  and start with the title screen. It saves the loudest sample since the
  stop before, and the named answers: `program`, `video.name` and
  `activity.flips` from `/api/status`.
- **What it reaches:** DirectShow's filter graph (RenderFile, the video
  window given to the game's window and back with put_Owner, the
  graph's last Release), ShowWindow(SW_SHOWMAXIMIZED) of the game's
  window after the film (#3827), and DirectInput's keyboard after the
  film (#3813). Before #3814 the screen was black from 60 s on. The
  build of the results below has #3814 but not #3827, which changes
  that ShowWindow call and the graph's last Release.
- **Limits:** it doesn't start a race.

## Results

From a build of main c22963f72. Each row gives the emulated time, the
instruction count, and the XXH3-128 of the picture and of the named
answers at the stop, and the loudest sample since the stop before.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 30000 | 30000000010 | 3336352 | `d2efa772ab464827e1330ac0e60ffd9e` | `2abaa73a204370dee9269a12c4718ec3` | 6367 |
| 40000 | 40000000010 | 3818094 | `9a3c3c7bfaadc6d8f688f6c3864d40c6` | `2abaa73a204370dee9269a12c4718ec3` | 28003 |
| 46000 | 46000000003 | 805619753 | `d72572f9f1a12a89ce11c6cd6c11719c` | `2d5229aad1dd971ff81566184b7ddd44` | 7751 |
| 50000 | 50000000003 | 1405611577 | `d72572f9f1a12a89ce11c6cd6c11719c` | `f39b67829b64df4b95b2ccdbfffdf322` | 0 |
| 60000 | 60000000003 | 2820605081 | `815d1fdeea98f1c3e7bd75ca4c20bb93` | `320ded1525a19c4c27a4458e5156b05e` | 24750 |
| 75000 | 75000000003 | 4934129574 | `3ce0c261cee7d2f3829029a005d5bbe0` | `d314d15ecbca1c8e1213157d6341bfab` | 24075 |
| 85000 | 85000000003 | 6371528243 | `d8fcc7cb9d6905d65ccf7f9743eb0e32` | `c6737efc0a4744c5ab94c783f706a968` | 20657 |
