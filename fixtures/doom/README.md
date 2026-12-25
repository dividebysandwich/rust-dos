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

## Scene: two players over IPX

Use the registered installation above and its `IPXSETUP.EXE`,
XXH3-128 `79ae82577f2aa7764fd968d3f1d4e458`. Make a private copy for
each guest. Both use the default 486 and SVGA, 30000 cycles, a US
keyboard and null audio. Join a single room on a relay bound to
`127.0.0.1`, with IPX enabled and online play disabled.

Enter `IPXSETUP -nodes 2 -warp 1 1` at both DOS prompts. After the
level opens and the screen transition ends, hold Up for 400 emulated
milliseconds on each guest. Check that both are playing E1M1 and
that `/api/net` reports IPX packets received and relay frames in both
directions. The two guests run live to exchange packets. Their
counter snapshots need not be at the same emulated time.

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

## Scene: sound

For what plays DOOM's music and effects: the Ultrasound with its patches
on drive X:, or a General MIDI synthesizer behind the MPU-401.

    python fixtures/run.py fixtures/doom/sound.plan.json --setup SETUP \
        --exe RUST-DOS --work WORK --name NAME --arg game=DIR

- **Setups:** `gus` has DOOM's effects and music on the Ultrasound. It
  loads each instrument's patch from `ULTRADIR` itself. `midi` has the
  music on General MIDI at 330h, which the same patches play as no
  SoundFont is set, and the effects on the Sound Blaster.
- **Its files:** each setup's `[autoexec]` copies the `DEFAULT.CFG` of the
  folder `GUS` or `SC55` over the game's. DOOM's setup program writes the
  same settings. `sound.files.json` has their hashes.
- **What it runs:** the plan types `DOOM` at 1 s. The title's music and
  the first demo with its own play until 22 s, with a picture and the
  loudest sample every 2 s from 6 s on. 30000 cycles, from 1995-04-11
  12:34:56.

Compare two runs of one setup, which use the same WORK one after the
other, with `fixtures/compare.py`.

### Results

Build: the branch `build/distro-without-gravis` at ae4806cd9, `quick`
profile, on Windows. A second run of each setup is identical, and so is
one of main at 8425db521.

`gus`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000050 | 1241 | `3d91a1dea2dfb104fd720331cf42a9d3` | `97aeb8a06aefe69e17c5938a5526f0a7` | 0 |
| 6000 | 6000000083 | 102731801 | `806981c11194dd38f807dfa598be1eb5` | `4507926dd1a7d5379b77321451304b8e` | 6308 |
| 8000 | 8000000016 | 149509135 | `806981c11194dd38f807dfa598be1eb5` | `4507926dd1a7d5379b77321451304b8e` | 3945 |
| 10000 | 10000000016 | 195752896 | `9232b84abd54008ed5f621c1ba9c8df6` | `4507926dd1a7d5379b77321451304b8e` | 4043 |
| 12000 | 12000000250 | 240399201 | `50c796e7b43e7bc3f69cc966685d4df1` | `4507926dd1a7d5379b77321451304b8e` | 1542 |
| 14000 | 14000000016 | 286197302 | `77221e66c09ead8c2925b451e1563e5a` | `4507926dd1a7d5379b77321451304b8e` | 4242 |
| 16000 | 16000000016 | 331468773 | `407173337675257978277423ab4fb9c1` | `4507926dd1a7d5379b77321451304b8e` | 9090 |
| 18000 | 18000000016 | 376792600 | `7dfe8e7acf9fa55cfd6d2c4370c105f0` | `4507926dd1a7d5379b77321451304b8e` | 10994 |
| 20000 | 20000000016 | 423386428 | `4ab017d34ef2d9eff3212eca54f01631` | `4507926dd1a7d5379b77321451304b8e` | 10788 |
| 22000 | 22000000016 | 468781717 | `b018988fc36b417074ad8e41db4ab969` | `4507926dd1a7d5379b77321451304b8e` | 13571 |

`midi`:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000050 | 1241 | `680ff794454dfb8579929a116f4673e9` | `97aeb8a06aefe69e17c5938a5526f0a7` | 0 |
| 6000 | 6000000016 | 117181647 | `806981c11194dd38f807dfa598be1eb5` | `4507926dd1a7d5379b77321451304b8e` | 6392 |
| 8000 | 8000000016 | 165200620 | `265b62f0bab9df1c587bba069f7f3cf7` | `4507926dd1a7d5379b77321451304b8e` | 2972 |
| 10000 | 10000000016 | 209926997 | `6f574d970b246225abf448963d9b9b35` | `4507926dd1a7d5379b77321451304b8e` | 1653 |
| 12000 | 12000000016 | 256033978 | `e164029be4f61dcd06398aabfa79013c` | `4507926dd1a7d5379b77321451304b8e` | 4687 |
| 14000 | 14000000016 | 301834037 | `4b30de6b1bd9c76ef4f872c45df4720d` | `4507926dd1a7d5379b77321451304b8e` | 8972 |
| 16000 | 16000000016 | 347240913 | `226c31cb401a0a409ea76cd7ed89e867` | `4507926dd1a7d5379b77321451304b8e` | 13504 |
| 18000 | 18000000116 | 394225161 | `cc08fce344d99b650c52771d55979f92` | `4507926dd1a7d5379b77321451304b8e` | 15311 |
| 20000 | 20000000150 | 440073179 | `600e88b04753b6b3d34cdb03004abf47` | `4507926dd1a7d5379b77321451304b8e` | 12884 |
| 22000 | 22000000016 | 486888506 | `112fb7ade22c0a2ca08741e0f604adc4` | `4507926dd1a7d5379b77321451304b8e` | 17407 |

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

## Scene: pad

For the gamepad as a keyboard (`[joystick] pad=keys`) and the debug
server's `pad` input event
([llm-debugging.md](../../docs/llm-debugging.md)). Two plans play the
same game at the same moments:

- `pad.plan.json` (setup `pad-keys`, whose `pad-keys.conf` is
  `svga.conf` with `pad=keys`) sends `pad` events: Select (Esc) opens
  the menu, Start (Enter) three times starts E1M1, then the D-pad's up
  walks for 1.5 s, B (Ctrl) fires and the D-pad's left turns for 0.7 s.
- `pad-keyboard.plan.json` (setup `svga`) sends the same keys as `key`
  events, for a build without the `pad` event.

Both wait for the prompt and for DOOM's video mode as the `waits` scene
does, and run at 20000 cycles from 1995-04-11 12:34:56, with pictures at
6, 10, 11, 12, 13 and 15 s.

    python fixtures/run.py fixtures/doom/pad.plan.json --setup pad-keys \
        --exe RUST-DOS --work WORK --name NAME --arg game=DIR
    python fixtures/run.py fixtures/doom/pad-keyboard.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME --arg game=DIR

A build without `pad` refuses `pad-keys.conf` ("unknown setting 'pad'")
and the `pad` events.

### Results

Builds: the branch `feat/issue-3030-pad-keyboard` at 77a9f8ec, and main
at 3fe3f1e2, release, on Windows. The branch's build log shows every
workspace package compiled from that checkout, and none reused.

`pad`, on the branch (two runs, identical):

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1010550 | 0 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 6000 | 6000000000 | 99062741 | `ea0b78263d861af9476ddbea52ac39c3` | `709b3f124432bfcbe40764339755b483` |
| 10000 | 10000000000 | 164666500 | `54e1d5a935fdd3eacb2197d2be7affab` | `709b3f124432bfcbe40764339755b483` |
| 11000 | 11000000000 | 181618370 | `991acd9342929700314cb2b4bdcc4f22` | `709b3f124432bfcbe40764339755b483` |
| 12000 | 12000000000 | 198448803 | `b6d24743d16afc2dbf490475cfe38fe3` | `709b3f124432bfcbe40764339755b483` |
| 13000 | 13000000000 | 215163795 | `b90e79a0895c43f60ea22ec4b3740d95` | `709b3f124432bfcbe40764339755b483` |
| 15000 | 15000000000 | 249473601 | `2c35f18623b3f85cb287f00f77611920` | `709b3f124432bfcbe40764339755b483` |

`pad-keyboard`, on main and on the branch (identical):

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1010550 | 0 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 6000 | 6000000000 | 99062776 | `ea0b78263d861af9476ddbea52ac39c3` | `709b3f124432bfcbe40764339755b483` |
| 10000 | 10000000000 | 164666500 | `54e1d5a935fdd3eacb2197d2be7affab` | `709b3f124432bfcbe40764339755b483` |
| 11000 | 11000000550 | 181608702 | `8e250a0f81bbd169c897a06575f0ebce` | `709b3f124432bfcbe40764339755b483` |
| 12000 | 12000000000 | 198459766 | `2eaa785d4d33438f8fc8171843accd29` | `709b3f124432bfcbe40764339755b483` |
| 13000 | 13000000000 | 215182985 | `d707b98e50dacfb17932522028609aca` | `709b3f124432bfcbe40764339755b483` |
| 15000 | 15000000150 | 249446145 | `5b6d468d8b3eecd4e98432e53888c78e` | `709b3f124432bfcbe40764339755b483` |

The two plans give the same menu at 6 s and the same start of E1M1 at
10 s. From 11 s on the pictures differ, though they show the same walk,
shot (49 bullets) and turn: `key` events go in one scan code per input
point and wait while the program hasn't read the one before, while the
pad's keys go in at once, so the keyboard plan's input ends 140 ms
later (delivered at 13.47 s against 13.33 s) and its walk and turn last
a little longer.

## Scene: on-screen keyboard

`osk.py` types with the on-screen keyboard (`src/config_ui/osk.rs`)
and the debug server's virtual host gamepad alone (`POST
/api/host/pad`), no key and no click:

    python fixtures/doom/osk.py --exe RUST-DOS --game DIR --work WORK

It starts the emulator hidden with `svga.conf` and C: on the game's
folder with an overlay in WORK, holds Select and R to open the keyboard,
types `DOOM` and Enter at the prompt, opens the menu with the keyboard's
Esc and starts a game (New Game, the first episode, the default skill),
then saves it in the first slot: Esc, the keyboard's Down three times,
Enter twice, Backspace (the top button) to clear the slot's name, and
`PAD` typed on the keyboard, then Enter. The bottom button closes the
keyboard. It passes when `DOOMSAV0.DSG` in the overlay has the name
`PAD`.

The keyboard reads the pad at the host's frames and times its hold by
the host's clock, so the run isn't deterministic: it waits for the
prompt and for DOOM's graphics mode, and leaves time between the steps.
The pictures it takes (`osk-*.png` in WORK) stay out of the repository.

## Scene: joystick

For DOOM's own joystick code. `joystick.plan.json` (setup `svga`) picks
Keyboard + Joystick in `SETUP.EXE`, does the calibration DOOM asks for as
it starts (centre, upper left, lower right), and plays E1M1: 2 s at rest,
0.7 s of the stick up, left, right and down, and 3 s at rest.

    python fixtures/run.py fixtures/doom/joystick.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME --arg game=DIR

The view stands still while the stick is at rest, and each direction
moves it. It reaches the game port (`GamePort::read` in
`src/joystick.rs`), which DOOM polls itself.

### Results

The branch `fix/gameport-axes-apart` at e4eabb24a (quick profile, on
Windows). Main at 30ff6bb17 (release) gives the same picture at every
stop, with other instruction counts:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1010550 | 0 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 30000 | 30000000000 | 380259434 | `db039af1ae0f370d57314bf879371d8f` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 40000 | 40000000000 | 546986254 | `91c9b82a244e3bcf610a69154cd3619e` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 42000 | 42000000000 | 580506217 | `05436ebac01a359b25fcfac3051601a6` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 43200 | 43200000000 | 600724256 | `d740300131b1436365aa0cbc21b5240f` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 44400 | 44400000000 | 620806026 | `abd4e558d89305f28b9069b78ab5211a` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 45600 | 45600000000 | 640875132 | `f4207074cdd2a04beb37955f497d04a3` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 46800 | 46800000100 | 661014908 | `334404cfeec06d79816e496f50dec2e8` | `7efcc73e42cab747a408c4fcaa5049e9` |
| 49800 | 49800000000 | 711131351 | `7174b102192d957b3b2b61c98338ba95` | `7efcc73e42cab747a408c4fcaa5049e9` |
