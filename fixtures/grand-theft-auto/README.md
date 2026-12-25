# Grand Theft Auto (1997)

## Release and setup

The USA CD (ASC Games): the installed game comes from its own setup,
which put it in `C:\GTA`, both the DOS and the Windows version. No later
patch was found on the disc or in the publisher patches at hand. The
sound card and the controls are as the setup left them.

- `--arg game=DIR` is the drive C: with the `GTA` folder, through an
  overlay.
- `--arg disc=FILE` is the disc's CUE sheet, which names eleven track
  files. It is D:, read-only, as a CD-ROM.

## Scene: pad

    python fixtures/run.py fixtures/grand-theft-auto/pad.plan.json \
        --setup pad --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it plays:** the DOS version with a gamepad. In the start menu,
  Calibrate Joysticks, with the stick at rest, to the upper left, to the
  lower right and at rest again, then Choose Controls, Joystick, and the
  low-colour game. There the figure stands for 2 s, turns left, turns
  right (the stick) and walks (the pad's B, the port's first button).
- **What it shows:** in the calibration the first stick's dot is in the
  corner it is pushed to, and in the middle at rest once the stick has
  been to both corners. Before that, at the first stop, the launcher has
  no range yet and draws it in the lower right corner, where the second
  stick's dot stays, since that stick isn't moved. In the game the
  figure stands still until the stick turns it. A build whose axes all
  trip at the same read keeps both dots in the middle at all four stops,
  and its figure turns round by itself.
- **What it reaches:** the game port's one-shots (`GamePort::read` in
  `src/joystick.rs`), polled by `K.EXE` and `GTA8.EXE` themselves.

### Results

The branch `fix/gameport-axes-apart` at e4eabb24a (quick profile, on
Windows), two runs, identical:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1000005 | 9 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 6000 | 6000000525 | 54698069 | `4222204761025d8a329d47a1be89eefd` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 9000 | 9000000785 | 80793239 | `1e1d91f4ab84fc355167d56d4ce9fb4f` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 9500 | 9500000005 | 89720401 | `10562cc14a98ffd304bbe81cca1491d2` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 10000 | 10000000660 | 98638297 | `1e1d91f4ab84fc355167d56d4ce9fb4f` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 10500 | 10500000805 | 107565437 | `0ed54dfd526b8164d8dbff16dde3deef` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 20000 | 20000020455 | 171210742 | `dd76cd8c7587905e7e66ebf728f00de2` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 30000 | 30000000000 | 1320737648 | `657d01fa09c23d32e209796077b4b98c` | `e8989d9cdca840b44747a4930c457c4e` |
| 55000 | 55000000000 | 3118633379 | `26a217cdba4ffa78f7935ad49c301ac3` | `e8989d9cdca840b44747a4930c457c4e` |
| 57000 | 57000000000 | 3428856185 | `6064e20beb479002f76ab1f3d422a9c5` | `e8989d9cdca840b44747a4930c457c4e` |
| 58000 | 58000000000 | 3553545090 | `92560232e6e3f69389258f309358f9c2` | `e8989d9cdca840b44747a4930c457c4e` |
| 59500 | 59500000000 | 3710201696 | `3239099265476260dadd343379befb34` | `e8989d9cdca840b44747a4930c457c4e` |
| 61000 | 61000000000 | 3880664303 | `4307d92f1910b59fd85a002ff4d24151` | `e8989d9cdca840b44747a4930c457c4e` |

Main at 30ff6bb17 (release, on Windows). The four pictures of the
calibration are one and the same:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 1 | 1000005 | 9 | none | `12e4b83d8baa7b832119af9bdf5d9f13` |
| 6000 | 6000000525 | 54698069 | `4222204761025d8a329d47a1be89eefd` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 9000 | 9000000705 | 80792623 | `6277245c11c6cc392e9522c2e896217b` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 9500 | 9500000745 | 89719346 | `6277245c11c6cc392e9522c2e896217b` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 10000 | 10000000700 | 98636704 | `6277245c11c6cc392e9522c2e896217b` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 10500 | 10500000395 | 107563354 | `6277245c11c6cc392e9522c2e896217b` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 20000 | 20000020505 | 171205751 | `dd76cd8c7587905e7e66ebf728f00de2` | `65255775b0dcb3c8a81fd3ce025a4645` |
| 30000 | 30000000000 | 1320731290 | `657d01fa09c23d32e209796077b4b98c` | `e8989d9cdca840b44747a4930c457c4e` |
| 55000 | 55000000000 | 3098181018 | `01e03eef2b3e8e67027e52fae06f2364` | `e8989d9cdca840b44747a4930c457c4e` |
| 57000 | 57000000000 | 3407520424 | `7d13092952b4aac51be20faf3bc4e23c` | `e8989d9cdca840b44747a4930c457c4e` |
| 58000 | 58000000000 | 3519679329 | `223d4fc49f90b5427d4d9b8bfd028e75` | `e8989d9cdca840b44747a4930c457c4e` |
| 59500 | 59500000000 | 3678411935 | `3a9e4c94db7aaad932c9bfa3e6f9befd` | `e8989d9cdca840b44747a4930c457c4e` |
| 61000 | 61000000000 | 3849709342 | `1ee5cfd71d37dce2dcaef6638b8410fb` | `e8989d9cdca840b44747a4930c457c4e` |
