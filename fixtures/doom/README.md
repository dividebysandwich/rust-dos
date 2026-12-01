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

## Scene: capture

For `POST /api/capture` and `POST /api/memory/dump`
([llm-debugging.md](../../docs/llm-debugging.md)), which a plan can't
send. So `capture.py` plays `capture.plan.json` with `fixtures/run.py`
and adds those steps:

    python fixtures/doom/capture.py --exe RUST-DOS --work WORK \
        --name NAME --arg game=DIR

- **What it runs:** the plan types `DOOM -nosound -nomusic` at 1 s.
  The picture at 8 s is the wipe from the title to the first demo, which
  plays in the pictures at 12, 16 and 20 s. 30000 cycles, from
  1995-04-11 12:34:56.
- **What the driver adds:** while the machine is paused at the 12 s
  stop, it arms a capture of the six entries in `capture.py`, with
  `max_per_entry` 50, `max_total` 400 and `stack_bytes` 64. It sets a
  breakpoint at the third entry and lets the machine run to it three
  times. There it reads the registers and four stretches of memory (512
  bytes at SS:ESP, 256 at the entry, 4 KB at DS:1000 and 64 KB at 1 MB),
  writes a dump of the address space, and deletes the breakpoint. The
  runner then goes on to its 16 s stop.
- **What it checks:** after the run, it rebuilds the address space at
  the breakpoint from the base and the records up to it, as
  `llm-debugging.md` says a replay tool does. It compares that with the
  four stretches, the registers and every page of the dump. It writes
  `capture-result.json` in the run's folder: the XXH3-128 of the six
  files that the capture and the dump wrote, the counts, and those
  comparisons. That file has no host path. It exits with 22 if a
  comparison fails.
- **The entries:** six functions of `DOOM.EXE`, by linear address. They
  were the ones it called most in a trace of the 100 ms after 12 s. The
  addresses hold only for the `DOOM.EXE` in `files.json`, loaded the way
  this setup loads it. A plan's `break` stop needs the code bytes at its
  address, which are the program's, so the driver checks no code there.
  The hash of `DOOM.EXE` and the 50 hits at every entry show instead
  that the program and its layout are the expected ones.
- **Limits:** the machine runs on the interpreter while the capture is
  armed. Pages that aren't RAM (the video memory) aren't followed after
  the base, so the rebuilt copy of those differs from the dump wherever
  DOOM drew in between. `capture.py` replaces `stop_at_time` in
  `run.py` for its run, so it depends on that function's name and
  arguments. Tried on Windows only.

Compare two runs, which use the same WORK one after the other, with
both tools:

    python fixtures/compare.py WORK/A WORK/B --repeat
    python fixtures/doom/capture.py --compare WORK/A WORK/B

### Results

Build: the branch `lift-entry-capture` at 7794907a, release, on
Windows, with `fixtures/run.py` as of that commit. The build's log shows
every workspace package compiled from that checkout, and none reused.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1000 | 1000000050 | 1241 | `6862097a7408db7a722b13b747e1a69f` | `c4747e8b34973346e0ccd21eafcd01bb` |
| 8000 | 8000000016 | 189741505 | `2ec42122aa6b2169092c9087a85ec8e2` | `c01687941edf14b37ebd8605aa8b3f9c` |
| 12000 | 12000000016 | 305909320 | `d9a64a11acdeeace089d2f0b71d03d68` | `c01687941edf14b37ebd8605aa8b3f9c` |
| 16000 | 16000000016 | 420070442 | `173d983a38edb9250b81169619d280b0` | `c01687941edf14b37ebd8605aa8b3f9c` |
| 20000 | 20000000016 | 534110958 | `abd3792a85b032069bee8443e708cb8a` | `c01687941edf14b37ebd8605aa8b3f9c` |

The named answer `armed` (`GET /api/capture`) is false at every stop:
the capture is armed after the answers of the 12 s stop, and had ended
by 16 s.

The capture made 300 records, 50 at each entry, and stopped with
`max_per_entry`. `captures.bin` has 454,392 bytes, and the median record
744. The breakpoint stopped at 12017442450 ns, after 306409619
instructions, at the entry's third call (`hit` 2). The rebuilt address
space equals the four stretches read there and the registers. Of the
dump's 4096 pages, all 4040 pages of RAM equal the rebuilt ones, and 13
of the others differ.

| File | XXH3-128 |
|---|---|
| `capture/base.bin` | `dd694826b1983e4fe1cd4fbe48d0ae5f` |
| `capture/base.json` | `1f82dcc0ee206b22bb105df2def79b3d` |
| `capture/captures.bin` | `e1bfb62a6bd9717b5208be63b7db88af` |
| `capture/capture.json` | `20d4499329a7146aea40c3abfa0c9274` |
| `stop/stop.bin` | `67117d83d879387f0606e7cd4614aaa2` |
| `stop/stop.json` | `209618f910a954fbe92b5fccead11ad9` |
