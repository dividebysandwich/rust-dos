# GeoSafari Animals (1996)

The CD release by Educational Insights, installed on the built-in
Windows 98 SE by the CD's own setup. `GEOANMLS.EXE` is a 32-bit
Macromedia Director 5 projector. `files.json` has the XXH3-128 of
`GEOANMLS.EXE`, of the FileIO Xtra and the cast that it loads
(`XTRAS\FILEIO.X32`, `ANIMALS\CACHE.CST`), and of the CD image.

- `--arg game=DIR` is C:, with `G_SAFARI` in it: the installed copy, as
  the setup left it. The game keeps its players and scores in
  `ANIMALS\PLAYERS.ANM` and `SCORES.ANM`, and the scene's own play
  writes `GEOBYTES.ANM` and `N_NK001.ANM` beside them. `files.json`
  checks that the first two are empty and the other two aren't there: a
  copy with players saved lists them on New Names, and the wait for that
  screen isn't met. It also checks that C: has no `WINDOWS\QTW.INI`,
  `XOBGLU16.DLL` or `XOBGLU32.DLL`, which the game writes when it first
  starts: the results below come from a copy that had never been
  started. The run works on a copy of it.
- `--arg disc=FILE` is the CD's `.iso`, which is D:.

## Scene: question

    python fixtures/run.py fixtures/geosafari-animals/question.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `[autoexec]` starts `GEOANMLS.EXE`. Each click
  waits for the screen it is for (`wait_frame`) and comes 0.5 s after
  it: 1 Player on Choose Players, then Nicknames, the nickname Ace and
  OK, Animals Sound Off! in the list of games, Start on its preview and
  Ready. 7.5 and 17.5 s after the Ready screen the first question is on
  screen: nine animals, the question text and the player's clock.
- **The waits:** on the list of games the highlight runs down the
  titles, and on the preview and Ready screens the button flashes. Each
  wait's picture is one of these states, so it is met within one turn
  of the animation. The hashes include the arrow cursor, which stays
  where the last click left it.
- **Setup:** `toadforce` is the built-in Windows 98 SE at a 640x480
  desktop on the ToadForce card, drawn in software
  (`video.toadforce.renderer`, checked at every stop), with a Pentium II
  and 64 MB, without a window, at 80000 cycles.
- **What it shows:** the question screen's poll loop, which keeps the
  host busy (#4173). Each stop answers the instruction count and idle
  skip's counters (`idle_skip` in `/api/stats`): the proofs, the
  instructions they skipped, those they ran, and the failed and costly
  ones. Between the two question stops, main 47f8ccfa9 proves no loop
  and runs every instruction: 787,181,527 of them, with 8,058 proofs and
  527,967,831 instructions skipped at both stops.

### Results

Build: main at 47f8ccfa9. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1000 | 1000000000 | 75111245 | none | `1297951337abcc855b0588f049eac0ff` |
| choose-players+500 | 58740000000 | 4341681509 | `d640ed95022ed3bfcf4aa8724340539d` | `416f30f38ea3f8b0aa198d4e92ece362` |
| new-names+500 | 60710000000 | 4495335859 | `4c6942f9eef1f7f193a4b97381e9ce8b` | `fa58e829c619ef8aab0575c031e2e66f` |
| nicknames+500 | 61730000000 | 4571856891 | `eca79392eed583bad45a9953a348464e` | `792e5ebd6d46909ea6da10212cfb302e` |
| ace-picked+500 | 62350000000 | 4621345917 | `3750feef63faedf5e1d43f4d8c83218b` | `83bd70e2e4d5c9b7f713152f5efc346c` |
| games+500 | 68660000000 | 5122128720 | `1d6963378b078280cdd0729e718cd05b` | `52b1f4208ea029504ed173305c1ea5f3` |
| game-preview+500 | 70160000000 | 5238948519 | `0b8f66695380475199c42720694e96da` | `0ee6848ad1948c5275def4ab1d37c539` |
| game-started+500 | 77910000000 | 5850905890 | `123168ebe2edbd012cabbf04a9a408f2` | `10829c8ee627cf7ddcf11658c61a17f5` |
| game-started+7500 | 84910000000 | 6394931026 | `9eed2e4cc0f0c2a98c87a5eba5f6c005` | `1c924d79626cf764f7ad0849a267d8f6` |
| game-started+17500 | 94910000000 | 7182112553 | `32dc1c14dd12b0e8a4c9fc69cadba4c0` | `af1a347dc00829aef89b517606b097c7` |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| choose-players | wait_frame | 58240000000 | 4301834336 | 57230 |
| new-names | wait_frame | 60210000000 | 4455372575 | 1360 |
| nicknames | wait_frame | 61230000000 | 4531978686 | 410 |
| ace-picked | wait_frame | 61850000000 | 4581382854 | 10 |
| games | wait_frame | 68160000000 | 5082166700 | 5700 |
| game-preview | wait_frame | 69660000000 | 5199016000 | 890 |
| game-started | wait_frame | 77410000000 | 5810966105 | 7140 |
