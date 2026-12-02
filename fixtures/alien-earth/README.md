# Alien Earth (1998)

## Release and setup

Beam Software and Playmates Interactive's CD release for Windows 95.
The version is unknown: it isn't checked beyond the hashes in
`files.json`. The game is installed with the Maximum option on the
built-in Windows 98 SE, declining DirectX 5, and reads its data from
the disc. `--arg installed=` is the installed C: drive's folder (with
`Program Files\Alien Earth` and the install's `REGISTRY.REG`), used as
C: with an overlay, and `--arg disc=` is the disc's cue sheet, mounted
as a read-only CD-ROM on D:. `files.json` checks `Alien.exe`,
`REGISTRY.REG` and the disc image.

Both scenes use `toadforce.conf`: the built-in Windows 98 SE, a
ToadForce, `pentium_ii`, 64 MB. The `toadforce` setup draws in
software, as a deterministic run needs, and checks that at every stop.
112500 cycles, from 1998-10-01 12:00:00.

The films (the logos, the intro and the one after New) wait for the
DirectSound buffer's play cursor in a loop of 45 Win32 calls a pass,
37 of them GetAsyncKeyState, while 19 file mappings are open (#2730).
`/api/stats` `win32_calls` counts those calls, the calls made with a
mapping open, the sweeps of the mappings after a call, and the
asynchronous reads of the keyboard and the mouse and those that polled
the devices.

## Scene: films

    python fixtures/run.py fixtures/alien-earth/films.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=INSTALLED --arg disc=CUE

- **What it runs:** `Alien.exe` from power-on, with nothing pressed:
  the logo films, then the intro, then the main menu from about 110 s.
  Stops every 10 s from 15 s to 115 s.
- **What it reaches:** the films' loop of GetAsyncKeyState calls, about
  5.3 million calls a second, all with file mappings open: 599,631,113
  calls and 492,901,272 asynchronous reads by 115 s (#2730).
- **Limits:** no input, so the reads find no new key or move.

### Results

Main at 9dde59b5 and #2730's branch at cc543d82 gave the same pictures,
emulated times, instruction counts, answers and audio peaks at all 11
stops:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 15000 | 1652495640 | `5e8340abb4f5847a0b146c8ca9c00397` | 16181 |
| 25000 | 2750069903 | `055395b3fda34e1a47eb986e050debd2` | 19530 |
| 35000 | 3837944628 | `8c59c71e378dc88c44bcdf06dd6b8299` | 22448 |
| 45000 | 4925807695 | `4f85038cfdfa649bb313de99894122b6` | 32361 |
| 55000 | 6013689579 | `5ce82655f46a98f39c2fbb27d95b6e7b` | 32768 |
| 65000 | 7101568272 | `9579f5d99cc15d7b632dac71272eb87a` | 32768 |
| 75000 | 8189448093 | `b0314cbb095e9bdf445b66a73bf5e824` | 30914 |
| 85000 | 9277327352 | `4b6786b380b810bfb0d00c678c16bb2b` | 32768 |
| 95000 | 10365207034 | `74cdf35d81bd8a5eda68dc28c097bd2a` | 32768 |
| 105000 | 11453087767 | `d06f2409d0660523b2bc55f90fa4aef7` | 32767 |
| 115000 | 12197785763 | `3fb5f9cf4dd5e597f47b7ef05105059d` | 32768 |

## Scene: keys

    python fixtures/run.py fixtures/alien-earth/keys.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg installed=INSTALLED --arg disc=CUE

- **What it runs:** `Alien.exe` from power-on, with Escape pressed at
  20 s (in the publisher's logo, which it skips), at 45 s (in the
  intro, which it skips to the main menu), a click on New at 70 s
  (400, 210), which starts the new game's film, and Escape at 95 s,
  which skips that film to the first level.
- **What it reaches:** the films read each key press through
  GetAsyncKeyState, in the same loop as in `films`.
- **Limits:** the level isn't played.

### Results

Main at 9dde59b5 and #2730's branch at cc543d82 gave the same pictures,
emulated times, instruction counts, answers and audio peaks at all 13
stops:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 15000 | 1652495640 | `5e8340abb4f5847a0b146c8ca9c00397` | 16181 |
| 20000 | 2203372977 | `34a5585dfb323b92cfcd5730ffcc0aa1` | 19530 |
| 25000 | 2745168115 | `0a032bf20fe25643f8e9a2daa4464e8a` | 16964 |
| 35000 | 3833045716 | `eb8d4bc18d24441b04fcbc3d2b3a9ccf` | 22448 |
| 45000 | 4919717738 | `1f13ad86e74d82edd89006b3fb1a45c1` | 32768 |
| 50000 | 4974925615 | `3fb5f9cf4dd5e597f47b7ef05105059d` | 2845 |
| 60000 | 5081714175 | `3fb5f9cf4dd5e597f47b7ef05105059d` | 0 |
| 70000 | 5188494703 | `3fb5f9cf4dd5e597f47b7ef05105059d` | 0 |
| 75000 | 5702768424 | `2cd133bef483f5a0a379880401e4317e` | 6102 |
| 85000 | 6790649219 | `c3f200df4db167f4fda93ee6f6925a1d` | 18931 |
| 95000 | 7878530030 | `286660dcc8b7b118c2fb4e1d59b45683` | 28410 |
| 100000 | 7933975790 | `de4ed2ab0e019d142b980fde56c9de38` | 28675 |
| 110000 | 8032381387 | `a64feecba38939b0d0ce8c6994d07f88` | 27258 |
