# Dungeon Siege (2002)

## Release and setup

The two USA CDs, as BIN/CUE images, version 1.0 (the version the main
menu shows). The game is installed from the CDs with their own setup in
the built-in Windows 98 SE, with disc 2 put in when the setup asks.
`files.json` has the XXH3-128 of `DungeonSiege.exe` and of disc 1's
cue sheet and BIN file. The game checks for disc 1 at each start.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay: Windows' files and the game installed in
  `C:\Program Files\Microsoft Games\Dungeon Siege`.
- `--arg disc1=CUE` is disc 1's cue sheet, given to the read-only
  CD-ROM drive D:.

## Scene: main-menu

    python fixtures/run.py fixtures/dungeon-siege/main-menu.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=CUE

- **What it runs:** `DungeonSiege.exe` from `[autoexec]`. Its licence
  agreement is up at 15 s, where the plan clicks Accept. The logos
  follow, and the main menu is up at 80 s. The plan moves the mouse by
  (60, 40) at 82 s, and the last stop is at 85 s.
- **What it covers:** how the game steers its cursor. It hides the
  cursor (ShowCursor), reads GetCursorPos and puts the cursor back in
  the middle with SetCursorPos, with no capture and no DirectInput.
  `/api/status`'s `mouse.steering` says whether rust-dos takes it for a
  program that steers with the mouse, which the host's window captures
  the mouse for (#3721). Builds from before that field answer nothing
  there.
- **Setup:** `toadforce.conf`, the `svga_toadforce` machine with a
  Pentium III and 256 MB, 300000 cycles, start time
  2002-06-01 12:00:00, and no sound output (`audio_output=null`).
