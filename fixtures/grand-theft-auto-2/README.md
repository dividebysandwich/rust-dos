# Grand Theft Auto 2 (1999)

## Release and setup

The USA CD (En, Es), Rev 1; the game shows v9.6. It is installed with the
disc's own setup on the built-in Windows 98 SE, in the default folder,
`C:\Program Files\GTA2`, and was started once. Its settings are as the setup
and that start left them: the 3dfx renderer at 640x480, "Special
Recognition" on. The disc's readme names no later patch.

- `--arg game=DIR` is the C: drive with that install. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the CD's CUE sheet, with its BIN file beside it,
  which is D:.

## Scene: glide-options

    python fixtures/run.py fixtures/grand-theft-auto-2/glide-options.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `GTA2 MANAGER.EXE` from `[autoexec]`, on a 1024x768
  desktop, where all of its window is on the screen. The plan opens the
  Video page, turns "Special Recognition" off, with which the game takes
  Direct3D whatever renderer is chosen, and clicks GTA2. It leaves the film
  with Esc and chooses Options in the main menu.
- **What it shows:** the last picture, 5 s after Options, has the Manager
  with the game's minimized window at the lower left as a small caption. A
  build that resizes the minimized window as Glide closes has a grey box
  from there to the right and bottom edges of the desktop.
- **What it reaches:** ShowWindow(SW_SHOWMINNOACTIVE) while Glide 2 is
  open, then `grSstWinClose` (`tell_step` in `src/win32/glide/window.rs`).
- **Setup:** `voodoo3.conf`, a Voodoo3 that draws in software, so the
  pictures are the same on every host. 150000 cycles, from 1999-11-01
  12:00:00.

### Results

A quick build of 356b40e41. On main (d41add52a) only the last picture
differs, with the grey box:
`e4a3eefdba017e81134f3527ad425e23`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1 | 1007710 | 0 | none | `280b23911c25f29fa94c55b7754e08e3` | 0 |
| manager+1000 | 1010000010 | 363067 | `233a8434d19504cb377784c2393d9d29` | `bd443c216a8cda1c1b94cb38642d1eb2` | 0 |
| manager+2000 | 2010000010 | 652625 | none | `bd443c216a8cda1c1b94cb38642d1eb2` | 0 |
| manager+3000 | 3010000010 | 682693 | `fe45fa752b81bd8cdb4271164c7e30a5` | `bd443c216a8cda1c1b94cb38642d1eb2` | 0 |
| film+3000 | 21070000003 | 2161286190 | `92b71224a8ffbbb6e85359219ba62ca0` | `c24c0e5bf455807b852ea1602fa17cdf` | 21702 |
| menu+1000 | 22150000003 | 2321278571 | `db0a4455d2f98ee8b68c027ac071bb5d` | `c036f0aa782bf0692ae8ea89f2d05184` | 9479 |
| menu+2000 | 23150000003 | 2471114783 | `2bdbdd53158aebb55c0ab7b45984fee7` | `f9a5a12470caa32140ae0ac5d55afad4` | 19247 |
| menu+7000 | 28150000003 | 3220554758 | `cd0411daa7d5da0c1f5dea849da8c752` | `620ef5263775b9b2b3595090b9c068de` | 2568 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| manager | wait_frame | 10000010 | 360761 | 0 |
| film | wait_mode | 18070000003 | 1712215934 | 14949 |
| menu | wait_frame | 21150000003 | 2171395741 | 0 |
