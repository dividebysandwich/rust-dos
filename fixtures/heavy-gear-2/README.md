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

- **What it runs:** `HEAVY GEAR 2.EXE` from power-on. The first stop
  is at 20 s, in the intro film, which plays to the main menu at about
  92 s. Each menu screen is waited for by its picture (`wait_frame`)
  and clicked 1 s after it shows: Single Player on the main menu,
  Instant Action on the Single Player screen, and Launch on the Instant
  Action screen, with its list of terrains. The mission in Old
  Carlsbad starts about 18 s after Launch. The game draws it in 3D with
  no picture that stays, so the mission's stops count from the Instant
  Action screen's wait: at 28 s the plan holds keypad 8 for 3 s, at
  33 s it presses Escape, and at 37 s the mission menu (Abort Mission,
  Exit Game, Continue) is up. Later, in the mission, the enemy gears
  find the player's and the run goes another way; the stops come
  before that.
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
| main-menu+1000 | 93460000183 | 116831708 | `e64849adbfea475acbbded823d552c1e` | `97e81c130ae1a5c9ab04fac1577def93` | 18426 |
| single-player+1000 | 94980000010 | 122173654 | `5c7aea634c80ae4ed9dd30666ab21b98` | `97e81c130ae1a5c9ab04fac1577def93` | 13056 |
| instant-action+1000 | 97030000010 | 197002540 | `0cc87bb9dadbfc65088c3e6978589fc6` | `97e81c130ae1a5c9ab04fac1577def93` | 10752 |
| instant-action+28000 | 124030000003 | 4156369715 | `4e3d0306d115ef34f676c634e911d466` | `73ac69f200c628b95bab99c8a18566aa` | 9472 |
| instant-action+33000 | 129030000003 | 4900627372 | `d0beb5311c816c212259a09cd64de969` | `588239e35b3792c0557b8b6197c49479` | 4156 |
| instant-action+37000 | 133030000003 | 5498667959 | `019cc148950cf383c7d3a723d4fa12c9` | `4375df444f1d276603c0414fc8038ce8` | 1137 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| main-menu | wait_frame | 92460000010 | 115089581 | 72450 |
| single-player | wait_frame | 93980000010 | 120337245 | 60 |
| instant-action | wait_frame | 96030000010 | 187034446 | 590 |

A release build of main at 86ba004a7 merged with #4516 at cf065ecf0 and
#4520 at 5af144087 (`24aea5662600a979739d296a66bb499f`) gave the same
table. The ToadForce setup on the first build meets the same waits at
the same times and gives the same pictures up to the Instant Action
screen; in the mission it draws with OpenGL, so its pictures differ,
and they show the same scenes: the gear walking and the mission menu.
On main at 5a8e4794 the Instant Action screen's list is garbled, so the
wait for that screen isn't met.
