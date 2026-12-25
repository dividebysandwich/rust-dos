# M.I.A.: Missing in Action (CD, version 1.02)

## Release and setup

The English release of 1998 on two CDs, installed by its own setup on the
emulator's built-in Windows 98 SE into `C:\MIA`, with the publisher's
official patch 1.02 on top. `files.json` has the XXH3-128 of the patch's
`miarel.exe`, and of the first CD's Alcohol 120% descriptor and its data
file.

- `--arg game=DIR` is that C: drive. The run puts an overlay on it.
- `--arg disc=FILE` is the first CD's descriptor (.mds), which is D:.

## Scene: skipped-film

    python fixtures/run.py fixtures/mia-missing-in-action/skipped-film.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `MIA.EXE` from power-on, a click on Play M.I.A. at 9 s,
  and Esc at 19, 24, 30 and 36 s for the opening films. At 43 s it opens
  the folder on the desk, and at 48 s it clicks Mission Briefing, with Esc
  400 ms later. The campaign's film is on the screen at 53.4 s (`after1`),
  where it clicks once more. Esc at 73.4 s ends the film. The last stops
  are at 80.4 and 88.4 s.
- **Setup:** `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3,
  `pentium_ii`, 64 MB, a desktop of 800x600 at 16 bits, 200000 cycles, from
  1999-06-01 12:00:00.
- **What it reaches:** the game's own fault after a film that Esc skips
  (`fixtures/probe-mia-film-mouse`), which the game fix `mia-skipped-film`
  is for. The log names the fix as `MIAREL.EXE` loads, and the briefing of
  mission 1.1 is on the screen at the last two stops. Without the fix the
  game ends with a page fault at 4CBA43, and they show the prompt. The
  mouse rests from the last Esc on, so the scene doesn't reach new mouse
  events in the ring; the fix's tests in `tests/win32/win32_tests.rs` do.
