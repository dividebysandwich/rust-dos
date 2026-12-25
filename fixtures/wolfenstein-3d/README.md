# Wolfenstein 3D (shareware)

## Release and setup

The shareware episode, version 1.4, as the game suite installs it
(`wolf3d` in `tests/program/gamesuite/catalog.rs`). There is no
`CONFIG.WL1`, so the game starts with its default settings.

- `--arg game=DIR` is the game's folder, which is C: in the machine,
  through an overlay.

## Scene: pad

    python fixtures/run.py fixtures/wolfenstein-3d/pad.plan.json \
        --setup pad --exe RUST-DOS --work WORK --name NAME --arg game=DIR

- **What it plays:** Control, Joystick Enabled, and the calibration that
  asks for the upper left and the lower right corner. The menu then
  stays open for 5 s with the stick at rest. A new game follows, 2 s at
  rest, 0.7 s of the stick up, left, right and down, and 3 s at rest.
- **What it shows:** the menu's pistol stays on its line with the stick
  at rest, the view stands still at rest, and each direction moves it.
- **What it reaches:** the game port (`GamePort::read` in
  `src/joystick.rs`), which the game polls itself.

### Results

The branch `fix/gameport-axes-apart` at e4eabb24a (quick profile, on
Windows). Main at 30ff6bb17 (release) gives the same picture at every
stop, with other instruction counts:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1000050 | 9 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 10000 | 10000000000 | 161550782 | `c8538a200a98aa57ed21ac5b8071b094` | `325f6a7713f63a1f1919eda802d47269` |
| 28000 | 28000000150 | 363662693 | `599fe1a505ca2e1a1c33fa68fd7ee57c` | `325f6a7713f63a1f1919eda802d47269` |
| 33000 | 33000000800 | 403754470 | `599fe1a505ca2e1a1c33fa68fd7ee57c` | `325f6a7713f63a1f1919eda802d47269` |
| 50000 | 50000000950 | 510654000 | `0cd7696d7fd5895eeeb736af5e958362` | `325f6a7713f63a1f1919eda802d47269` |
| 52000 | 52000000000 | 519442864 | `0cd7696d7fd5895eeeb736af5e958362` | `325f6a7713f63a1f1919eda802d47269` |
| 53200 | 53200001550 | 523729163 | `fe2c9d9a2e59e57ab94a9d81327ee1fe` | `325f6a7713f63a1f1919eda802d47269` |
| 54400 | 54400001400 | 528046001 | `3af9026e0d1b4481b5b1a8d137d282bf` | `325f6a7713f63a1f1919eda802d47269` |
| 55600 | 55600000300 | 532183678 | `7d2ebfb37a43b57dddbdbdae046c6a34` | `325f6a7713f63a1f1919eda802d47269` |
| 56800 | 56800001000 | 537358721 | `8db88eabbad573aecb1533cab65776f2` | `325f6a7713f63a1f1919eda802d47269` |
| 59800 | 59800001150 | 551093497 | `5d3a92df355187e3466147acf0bf59d0` | `325f6a7713f63a1f1919eda802d47269` |
