# MechCommander 2

## Release and setup

Microsoft / FASA Interactive's MechCommander 2 (USA, 2001), from its CD
(CUE/BIN), with no official patch: none was found on the disc or in the
patches bucket. Installed via `D:\SETUP.EXE` (Full Install, 531.5 MB) to
`C:\Program Files\Microsoft Games\MechCommander2` on the built-in Windows
98 SE, with the initial Voodoo 3 hardware configuration completed once.
`Mc2Rel.exe` version resource: `00,1,6,2522` (`MechCommander 2 Game
Executable`). `files.json` gives the XXH3-128 of `Mc2Rel.exe`,
`binkw32.dll`, `options.cfg`, `orgprefs.cfg`, `sniff.dat`,
`REGISTRY.REG`, the cue sheet, and the disc image. No standalone
`GameOS.vxd` is present in the installed game folder.

- `--arg game=DIR` is the installed C: drive folder, with `Program Files`,
  `WINDOWS`, `REGISTRY.REG`, and post-configuration `options.cfg`,
  `orgprefs.cfg`, and `sniff.dat`. It is mounted as C: with an overlay.
- `--arg disc=FILE` is the CD's cue sheet (`MechCommander 2 (USA).cue`),
  mounted read-only as D:. SafeDisc 2 reads the disc image on launch.

## Scene: main-menu

    python fixtures/run.py \
        fixtures/mechcommander-2/main-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `Mc2Rel.exe` from power-on. Stop at 70 s captures the
  Microsoft intro film and presses Escape; stop at 80 s captures the FASA
  Interactive logo, presses Escape, and queues `wait_frame` for the main
  menu (`main-menu`, `timeout_ms` 45000). At `main-menu+1000` (`limit_ms`
  140000) it sends a single left mouse click at `400, 347` (**OPTIONS**)
  with `click_settle_ms` 50; at `main-menu+5000` (`limit_ms` 150000) it
  captures the highlighted OPTIONS button with its tooltip text.
- **Setups:** `voodoo3.conf`, built-in Windows 98 SE with an 800x600
  desktop, `pentium_ii`, 128 MB, `svga_voodoo3` drawing in software
  (checked at every stop via `video.voodoo.renderer`). 150000 cycles, from
  2001-07-01 12:00:00, `click_settle_ms` 50, with `audio_peak`.
- **What it shows:** SafeDisc 2 unpacking, `GameOS.vxd` loading
  (`MSVCRT.isleadbyte`, VMM `Out_Debug_String`, P6 `CR4.PCE`),
  `DPNET.Lobbied_Initialize` clearing `pdphConnection` (#4662), Bink video
  playback with audio, Direct3D 7 HAL setup, and the animated main menu.
- **Limits:** because the menu planet animates continuously behind the
  buttons, `wait_frame` (`timeout_ms` 45000, ~3x the 14870 ms wait)
  depends on reaching the menu at the same frame. The combined settled
  click on OPTIONS at `main-menu+1000` (`delivered_ns` 110 ms after
  `sent_ns`) reaches the highlighted button and its tooltip by
  `main-menu+5000`, before the Options dialog finishes opening. Gameplay
  in Mission 1 is not covered by this deterministic plan.

### Results

Build: a `--profile quick` build of the branch of #5439 at 9aadc8376, whose
dither the menu shows. Played from power-on (Voodoo3, software renderer).

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 70000 | 70000000003 | 9518576331 | `0a7e6e3b68c0fedaf2f048b349c160dd` | `99fa72da1f24e204a0af9ace00314d46` | 28569 |
| 80000 | 80000000010 | 9667838105 | `2997336667224cc7acf543600907353d` | `ee0de8bbf3fe82ce2273cc325199eeed` | 24935 |
| main-menu+1000 | 96000000010 | 10262941227 | `8b0968a46d38ad5f0a959f36f77d05fb` | `35778e35d9bdfc4fdf85e7caf7fbd0ea` | 12506 |
| main-menu+5000 | 100000000003 | 10833948497 | `20d16e22ec1c9297b8ad540664fe0cce` | `7696ec3b99729d7c36337541b259cb89` | 11287 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| main-menu | wait_frame | 95000000003 | 10225813198 | 14869 |

## Scene: mission

    python fixtures/run.py \
        fixtures/mechcommander-2/mission.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the scene above up to the main menu. It then clicks
  Load Game, loads the Carver V campaign that the list offers first,
  skips the news film with Escape, waits for the first mission to load
  and orders the three 'Mechs to walk.
- **Install:** `mission.files.json` has the hashes of a second install of
  the same disc. Its programs are the same as in `files.json`, and
  `options.cfg`, `sniff.dat` and `REGISTRY.REG` differ.
- **What it reaches:** MSVCRT's `__RTDynamicCast`: 1,361 calls by the last
  stop, counted from the `MSVCRT.__RTDynamicCast` lines of `emulator.log`
  and their "more" lines.
- **Limits:** the mission's first seconds, with no fight.

### Results

Build: main at 042a5a6aa. One run from power-on, without the state cache.
#5439 changed the menu's and the mission's dithering, so the wait has a
newer picture than this table. A run of its branch at 9aadc8376 met the
wait at the same emulated time and walked the same way.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 70000 | 70000000003 | 9517673731 | `4edcc001a682881cd1ddbabdf2580f06` | `316a4904ea59c1634021f31ec6cdf645` | 28516 |
| 80000 | 80000000010 | 9663267578 | `d74c408fcf441331498860837e2290e4` | `dc033d4f0c3fe40077462f6684b07086` | 21551 |
| main-menu+1000 | 96000000010 | 10258445767 | `594be5c2e405e3b8303bec64d6cd1024` | `f04ceb9a90a3759a50a663203a873283` | 12276 |
| main-menu+5000 | 100000000010 | 10394295763 | `8d1f951e7fd1f78d420b9bfd331d6f04` | `c305bfd13b08e49d0614426545b348ac` | 12924 |
| main-menu+15000 | 110000000003 | 11213355010 | `6a0808d7c20bb18604fb3c6fb60d945b` | `6ce660368a7cc37c8dcf9b38bd09b05a` | 32767 |
| main-menu+25000 | 120000000003 | 12533210218 | `1c57ebb6f5a8f63925d7b2d2f16e8488` | `8d1d7ae206dc04a53525a4e0034bdb88` | 31639 |
| main-menu+45000 | 140000000003 | 15458814033 | `b78222f353fc5e479bd192ebdbc10ce4` | `8d1d7ae206dc04a53525a4e0034bdb88` | 4656 |
| main-menu+55000 | 150000000003 | 16928591670 | `c4dd56fee83e23dbd9de3fd6e755c1ec` | `8d1d7ae206dc04a53525a4e0034bdb88` | 5410 |
| main-menu+65000 | 160000000003 | 18393070548 | `8895bedc6da161389f9913de2031d5cc` | `53593ce382faba9c286daecd73e679f4` | 11537 |
| main-menu+75000 | 170000000003 | 19857162911 | `6d7db9296e542e272111228f61ef21e2` | `fcea6ab720f5ed14d3e32274f24d03dd` | 11332 |
| main-menu+90000 | 185000000003 | 21795934104 | `99b93f69e2b40422ebe26783073e78db` | `cbdf5b4087dfc2f565d1fc592416d11b` | 23859 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| main-menu | wait_frame | 95000000003 | 10221298162 | 14869 |

## Scene: unlisted-card

    python fixtures/run.py \
        fixtures/mechcommander-2/unlisted-card.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the way of the scene above on the ToadForce, at fixed
  times: past the films, Load Game, the Carver V campaign, the first
  mission, and the order to walk. The install is that of `files.json`.
- **Setup:** `toadforce.conf`, as `voodoo3.conf` with `svga_toadforce`
  drawing in software.
- **What it shows:** the game fix `mechcommander-2-unlisted-card`. The
  card isn't in the game's VIDCARD.CSV. Without the fix the game draws
  everything itself: no `[game fix]` line in the log, few of the card's
  commands (`video.toadforce.commands`), terrain in blocks and no panels.
- **Limits:** as the scene above.
