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

