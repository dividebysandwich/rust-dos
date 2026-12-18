# GeoSafari History (1997)

The CD release by Educational Insights, version unknown, installed on
the built-in Windows 98 SE by the CD's own setup. `GEOHIST.EXE` is a
16-bit Macromedia Director 5 projector that loads its own segments
(#602). `files.json` has the XXH3-128 of `GEOHIST.EXE` and of the CD
image.

- `--arg game=DIR` is C:, with `G_SAFARI` in it: the installed copy.
  The run works on a copy of it.
- `--arg disc=FILE` is the CD's `.iso`, which is D:.

## Scene: start-game

    python fixtures/run.py fixtures/geosafari-history/start-game.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts `GEOHIST.EXE`. At 50 s the
  plan clicks 1 Player on Choose Players, then Nicknames, the nickname
  Ace and OK, then Great Leaders in the list of games at 66 s, and Start
  at 72 s. At 80 s the game has started: its nine portraits and the
  names' buttons are on screen, with Ready.
- **Setup:** `toadforce` is the built-in Windows 98 SE on the ToadForce
  card, drawn in software (checked at every stop), with a Pentium II and
  64 MB, without a window, at 80000 cycles.
- **What it shows:** before KERNEL had THHOOK (#3741), Choose Players
  and the screens after it had black rectangles where the projector
  had purged the pictures it draws them from, the screens came later,
  and Start stopped with "Not enough memory to load "Game5"".

On a build of 22cf1d307 the pictures' hashes at the stops are:

| Stop | Shot | Picture |
|---|---|---|
| 50 s | choose-players | `326e7e8fae7858bee0e8d34dd4b489d8` |
| 54 s | new-names | `217833b1a70f356a79bcaa63c5374a31` |
| 58 s | nicknames | `b3aa0c423bf5eb7ce915df51cc7fd641` |
| 66 s | games | `69a956b94a8f67b727f0af369d397d10` |
| 72 s | game-preview | `453fa92713cd5d8cf0850efef34f02be` |
| 80 s | game-started | `4209f0478b792ee4d95522e24510c517` |
