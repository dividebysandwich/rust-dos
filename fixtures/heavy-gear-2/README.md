# Heavy Gear II

## Release and setup

Activision's Heavy Gear II of 1999, from its CD, with no patch: none
was found on the disc, in its readme or in the patches bucket. The
setup was the CD's, a Maximum install to
`C:\Program Files\Activision\Heavy Gear 2` for "Greater than PII 300",
without its DirectX Media 6.0 step. `HEAVY GEAR 2.EXE` is an 18 KB
loader: the menus' `sscanf` calls and the key bindings are in
`SHELL.DLL` and `HG2SIM.DLL`, and the game starts `EARMUSF.EXE`.
`files.json` gives the XXH3-128 of those four programs, of
`BINDINGS.DEF` and the install's `REGISTRY.REG`, of the cue sheet and of
each track.

- `--arg game=DIR` is the folder that is C: in the machine, with the
  install under `Program Files` and the install's `REGISTRY.REG`, as
  the setup left it, before the game's first start. The game counts its
  starts in `WINDOWS\config.ear` and writes `INSTANTA.SGM` when Instant
  Action launches, so `files.json` gives the setup's `config.ear` and
  refuses a folder with an `INSTANTA.SGM`.
- `--arg disc=FILE` is the CD's cue sheet, which is D:. The game plays
  its films and music from it. run.py refuses a cue sheet with a
  subchannel file beside it: give it a folder that holds the sheet and
  the tracks alone.

## Scene: instant-action

    python fixtures/run.py \
        fixtures/heavy-gear-2/instant-action.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `HEAVY GEAR 2.EXE` from power-on. The intro film
  plays to about 95 s, then the main menu. At 100 s Single Player, at
  106 s Instant Action, and at 112 s, with the Instant Action screen
  and its list of terrains up, Launch. The mission in Old Carlsbad is
  on by 165 s, where the plan holds keypad 8 for 3 s, and at 170 s it
  presses Escape, which opens the mission menu (Abort Mission, Exit
  Game, Continue) by 174 s.
- **Clicks:** the game reads the mouse through DirectInput and moves
  its own pointer, so each click first moves the pointer into the top
  left corner, then by the button's place from there, with 200 ms
  between the events.
- **Setups:** `voodoo3.conf` and `toadforce.conf`, the built-in
  Windows 98 SE with an 800x600 desktop, `pentium_ii`, 128 MB, the
  folder as C: with an overlay. `voodoo3` has `svga_voodoo3`, which the
  plan checks at every stop by `video.adapter`. `toadforce` has
  `svga_toadforce`, drawing with OpenGL, which the plan checks at every
  stop by `video.toadforce.renderer`. 150000 cycles, from 1999-06-01
  12:00:00, with `audio_peak`.
- **What it shows:** the list of terrains, which the game splits into
  lines with `sscanf(p, "%[^\r\n" "\0" "]%n", ...)` (#4515): Old
  Carlsbad, Karaq Wastes, Ice Arena and so on. Then that the keys
  found by their DirectInput names work (#4514): keypad 8 walks the
  gear forward, and Escape opens the mission menu. The scene needs the
  fixes of #4516 and #4520. A build without them shows "Old Carlsbad",
  "d Carlsbad", "Carlsbad" in the list, the gear doesn't move, and
  Escape does nothing.

### Results

Build: #4516 at d8bda1683 merged with #4520 at 965ffcd44 (XXH3-128 of
the program `2f77de5a7a9161405b4aededc1f63fbc`), with the runner at
cd062f1e. One run from power-on, Voodoo 3.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000010 | 111817824 | `0955d6c0becbf9653cf224de79e3149e` | `97e81c130ae1a5c9ab04fac1577def93` | 15589 |
| 100000 | 100000000010 | 128271367 | `e64849adbfea475acbbded823d552c1e` | `97e81c130ae1a5c9ab04fac1577def93` | 18426 |
| 106000 | 106000000010 | 141874052 | `5c7aea634c80ae4ed9dd30666ab21b98` | `97e81c130ae1a5c9ab04fac1577def93` | 12800 |
| 112000 | 112000000010 | 256314573 | `0cc87bb9dadbfc65088c3e6978589fc6` | `97e81c130ae1a5c9ab04fac1577def93` | 11520 |
| 165000 | 165000000003 | 8087346094 | `93d00ef4c017d90d3af6a6b462c0c415` | `55d1cc654113034d383ebacbfd701de8` | 20098 |
| 170000 | 170000000003 | 8832263851 | `d56e07c912d4ce2049ab4167b8a06380` | `83d3d26c9a677d8de93ebfaaa25a62a4` | 10178 |
| 174000 | 174000000003 | 9430671991 | `1cab1fb58650060845bb8c8a1de1ff3e` | `40b92e25fff5ec25cff8891e9577fdad` | 1017 |

The same plan with the ToadForce setup on that build reaches the same
scenes: the full list of terrains, the gear walking and the mission
menu.
