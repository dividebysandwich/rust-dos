# GeoSafari Animals (1996)

The CD release by Educational Insights, installed on the built-in
Windows 98 SE by the CD's own setup. `GEOANMLS.EXE` is a 32-bit
Macromedia Director 5 projector. `files.json` has the XXH3-128 of
`GEOANMLS.EXE` and of the CD image.

- `--arg game=DIR` is C:, with `G_SAFARI` in it: the installed copy.
  The run works on a copy of it.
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
  desktop on the ToadForce card, drawn in software (checked at every
  stop), with a Pentium II and 64 MB, without a window, at 80000
  cycles.
- **What it shows:** the question screen's poll loop, which keeps the
  host busy (#4173). Each stop answers the instruction count and idle
  skip's counters (`idle_skip` in `/api/stats`): the proofs, the
  instructions they skipped, those they ran, and the failed and costly
  ones. Between the two question stops, main 47f8ccfa9 proves no loop
  and runs every instruction.
