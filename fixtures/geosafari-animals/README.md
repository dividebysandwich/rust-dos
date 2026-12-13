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

- **What it runs:** `[autoexec]` starts `GEOANMLS.EXE`. At 70 s the
  plan clicks 1 Player on Choose Players, then Nicknames, the nickname
  Ace and OK, then Animals Sound Off! in the list of games at 87 s,
  Start at 93 s and Ready at 103 s. At 110 and 120 s the first question
  is on screen: nine animals, the question text and the player's clock.
- **Setup:** `toadforce` is the built-in Windows 98 SE at a 640x480
  desktop on the ToadForce card, drawn in software (checked at every
  stop), with a Pentium II and 64 MB, without a window, at 80000
  cycles.
- **What it shows:** the question screen's poll loop, which keeps the
  host busy (#4173). Each stop answers the instruction count and idle
  skip's counters (`idle_skip` in `/api/stats`): the proofs, the
  instructions they skipped, those they ran, and the failed and costly
  ones. Between 110 and 120 s, main 47f8ccfa9 proves no loop and runs
  every instruction.
