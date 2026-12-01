# DOOM (registered, 1.9)

## Release and setup

The registered DOOM 1.9 for DOS, installed: `DOOM.EXE` has 709,905
bytes and `DOOM.WAD` 11,159,840, the sizes of id's 1.9 release.
`files.json` has the XXH3-128 of `DOOM.EXE`, `DOOM.WAD` and
`DEFAULT.CFG`, and says that none of the other IWADs that DOOM looks for
is there, since it plays the first one it finds. `DEFAULT.CFG` holds the
controls and the sound settings (a Sound Blaster at 220, IRQ 7, DMA 1,
for the effects and the music), so it can be different in another
install, and the run is then refused.

The game suite has the shareware DOOM
([game-suite.md](../../docs/game-suite.md)), but it can't download this
release, and its harness has no debug server, so these scenes are here.

- `--arg game=DIR` is the game's folder, which is C: in the machine,
  with an overlay.

`svga.conf` keeps rust-dos's defaults (a 486 with 16 MB and the SVGA
card) and sets the keyboard layout. Its `[autoexec]` clears the screen
and changes to C:, so each scene starts at the prompt.

## Scene: waits

For the waits of `POST /api/input/batch` and for `--input-script`
([llm-debugging.md](../../docs/llm-debugging.md), "Scripts that wait for
the machine"). `waits.py` plays a plan with `fixtures/run.py` and adds
what a plan can't do:

    python fixtures/doom/waits.py --mode MODE --exe RUST-DOS --work WORK \
        --name NAME --arg game=DIR

- **The script:** `waits.json` waits for the prompt to poll the
  keyboard (`wait_poll`), types `DOOM`, waits for the video mode to
  change (`wait_mode`, up to 30 s), then waits 4 s and presses Esc, and
  Enter three times, 500 ms apart. That opens the menu, and picks New
  Game, the first episode and the default skill. DOOM runs with the
  sound of `DEFAULT.CFG`.
- **Modes:** `batch` plays `waits.plan.json`, which sends the events of
  `waits.json` as the input of its 1 ms stop (the driver checks that
  they are the same). `script` plays `scripted.plan.json`, which sends
  no input, with the emulator started with `--input-script waits.json`.
  `timeout` plays `scripted.plan.json`, and at the 1 ms stop the driver
  sends a `wait_text` for text that never appears, with `timeout_ms`
  2000, and a typed `DIR` after it.
- **Settings:** the stops are at 1, 6, 10 and 14 s, with a picture at
  each but the first, 20000 cycles, from 1995-04-11 12:34:56.
- **What it saves:** before the runner goes on to the last stop, the
  driver reads the journal's `wait_met` and `op_failed` entries, and in
  `timeout` mode its `input_delivered` entries and the operation's end.
  It writes them to `waits-result.json` in the run's folder, without
  the host's times, and that file has no host path. The records that
  `run.py` writes don't have `--input-script`: `waits-result.json` has
  it as `extra`.
- **Limits:** `waits.py` replaces `stop_at_time` and `spawn` in `run.py`
  for its run, so it depends on those functions' names and arguments.
  The two plans differ, so `compare.py` refuses to compare a `batch`
  run with a `script` run: compare their `--table` output instead.
  Tried on Windows only.

Compare two runs of one mode, which use the same WORK one after the
other, with both tools:

    python fixtures/compare.py WORK/A WORK/B --repeat
    python fixtures/doom/waits.py --compare WORK/A WORK/B

### Results

Build: the branch `lift-scenario-waits` at d9ab0b3e, release, on
Windows, with `fixtures/run.py` as of that commit. The build's log shows
every workspace package compiled from that checkout, and none reused.

`batch` and `script` give the same table. The pictures show DOOM's menu
at 6 s, and E1M1 at 10 and 14 s.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1000750 | 0 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 6000 | 6000000000 | 111637745 | `ea0b78263d861af9476ddbea52ac39c3` | `709b3f124432bfcbe40764339755b483` |
| 10000 | 10000000000 | 189489388 | `b85f500b7cb1135e66f3524d7fe3da4b` | `709b3f124432bfcbe40764339755b483` |
| 14000 | 14000000000 | 266903393 | `4076ff90b2ac4fe246cda63be5c9bf67` | `709b3f124432bfcbe40764339755b483` |

In both, `wait_poll` ends at 20000050 ns (after 27 instructions,
`waited_ms` 10) and `wait_mode` at 1380000500 ns (after 20194082,
`waited_ms` 1180). Their `waits-result.json` differ only in `mode` and
`extra`.

`timeout`: the batch fails at 2010000050 ns, after 2485 instructions,
with `wait_timeout: wait_text (event 0) not met within 2000 ms` and the
`wait` object. No input is delivered, so `DIR` is dropped, and every
picture is the prompt:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1000750 | 0 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 6000 | 6000000050 | 7424 | `6862097a7408db7a722b13b747e1a69f` | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 10000 | 10000000050 | 12373 | `6862097a7408db7a722b13b747e1a69f` | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 14000 | 14000000050 | 17309 | `6862097a7408db7a722b13b747e1a69f` | `12e4b83d8baa7b832119af9bdf5d9f13` |
