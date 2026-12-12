# Etherlords (2001)

## Release and setup

Etherlords (Fishtank Interactive, Nival Interactive), the US English
release on two CDs (November 2001). It is installed on the built-in
Windows 98 SE from disc 1 to the default folder,
`C:\Program Files\Fishtank Interactive\Etherlords`. No patch is applied.

`files.json` has the XXH3-128 of `Etherlords.exe`, `settings.ini`,
`binkw32.dll`, `mss32.dll`, the registry file and the two disc images.

- `--arg game=DIR` is the installed C: drive's folder, with
  `Program Files` and `REGISTRY.REG` in it. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc1=FILE` and `--arg disc2=FILE` are the CUE sheets, each
  with its BIN file beside it. Disc 1 is in D: from the start.

`toadforce.conf` runs the game on the ToadForce, a Pentium III with
256 MB, from `[autoexec]`.

## Scene: vital-mission1

    python fixtures/run.py fixtures/etherlords/vital-mission1.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc1=FILE --arg disc2=FILE

- **What it runs:** the game from power-on at 150000 cycles. Escape
  skips the intro (40, 46 and 52 s), then clicks pick New Game (64 s),
  the campaigns (72 s), the Vital campaign (82 and 84 s), go on past the
  campaign's text (114 s) and start the first mission from its briefing
  (159 s).
- **Shots:** the intro, the main menu, each page on the way, the loading
  bar at 200 and 240 s, and the mission's map at 280 and 320 s.
- **What it shows:** the first mission loads its map. Its files select
  players with `player[@id=1]`, a filter that compares with a number.
  On main bc83f6175 the built-in MSXML.DLL fails that pattern, the
  game throws an exception over the loading bar and ends with
  "abnormal program termination"; the branch of #3940 reaches the map
  with the tutorial's first screen by 280 s.
