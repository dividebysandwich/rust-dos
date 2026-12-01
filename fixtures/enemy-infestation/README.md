# Enemy Infestation (CD)

## Release and setup

The setup scene runs the setup on the game's disc, and nothing has to be
installed. The disc's release is unknown; the in-game options panel shows
"v1.1 95/4.1". Its image's XXH3-128 is in `files.json`.

- `--arg empty=DIR` is an empty folder, which is C: in the machine.
  `files.json` only checks that it has no `WINDOWS`, so look at the
  folder before a run.
- `--arg disc=FILE` is the game's disc image (`.iso`), which is D:.

The prologue-credits scene starts the installed game, and has its own
list of files, `prologue-credits.files.json`:

- `--arg installed=DIR` is C: after the game was installed from the disc
  on the built-in Windows 98 SE, in `C:\Program Files\Enemy
  Infestation`, with the setup's `REGISTRY.REG` and `WINDOWS` folder.
  The setup's options weren't recorded. The install has no maps: the game
  copies the one a mission needs from the disc when it starts. The list
  gives `EI.EXE`, `SMACKW32.DLL` and `DEFAULTS.DAT`, the file of options
  and progress that the game reads when it starts. The copy the scene
  was recorded with had no mission done, so the menu offers the tutorial
  and the prologue, and it had one saved game, which the scene doesn't
  load.
- `--arg disc=FILE` is the disc image, as above.

## Scene: setup

    python fixtures/run.py fixtures/enemy-infestation/setup.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** `SETUP.EXE` in the disc's root folder, with no input.
  The stops are at 8, 14 and 20 s.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a
  Voodoo3 drawn in software (checked at every stop), `pentium_ii`, and
  the empty folder as C: with an overlay. 100000 cycles, from
  1999-06-01 12:00:00.
- **What it reaches:** the built-in Windows starts InstallShield's
  32-bit engine in place of its 16-bit launcher. The emulator's log has
  "is InstallShield's setup launcher: its engine runs" for the setup,
  and the pictures show the setup's Welcome page. `compare.py` doesn't
  compare logs, so look for the line in both runs.
- **Limits:** nothing is pressed, so the setup stays on that page and
  installs nothing. The three pictures are the same. The named answers
  (`video.voodoo.triangles` and `activity.flips`) are 0 at 20 s and the
  same at every stop, so they show nothing about the launcher. The
  launcher is started from the DOS prompt, so the scene doesn't cover
  one that a Win32 program, a RunOnce command or a Windows 3.1 program
  starts.

### Results

Build: main at bed989ed, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout, and none reused. Two runs gave the
same results, with the runner at 51554a18, which sets
`RUST_DOS_VOODOO_THREADS` to `0`. Both runs' logs have the line.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000000 | 798226172 | `bec623522bbf321d462e8c12aeb0fcaa` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 14000 | 14000000000 | 1398217997 | `bec623522bbf321d462e8c12aeb0fcaa` | `3e3e0df62fc26b4fc8cd965b541c5469` |
| 20000 | 20000000000 | 1998209747 | `bec623522bbf321d462e8c12aeb0fcaa` | `3e3e0df62fc26b4fc8cd965b541c5469` |

## Scene: prologue-credits

    python fixtures/run.py \
        fixtures/enemy-infestation/prologue-credits.plan.json \
        --setup voodoo3-game --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the installed game from power-on, with C: under an
  overlay. Escape at 30 and 36 s ends the two films of the intro. At
  42 s the plan clicks Single Player, at 45 s the prologue and Go, and at
  50 s Go under the briefing. The map is copied to C: and the prologue
  starts. At 80 s the plan drags a box around the four colonists, sets
  them to fight (F5) and sends them at the alien in the room beside
  them. At 100 s it clicks Menu and Quit, and at 106 s Exit Game, which
  ends the game with its credits. The stops are at 30, 36, 42, 45, 50,
  80, 90, 100, 106, 112, 120 and 130 s, with pictures at all but 30, 36,
  45 and 112 s.
- **Setup:** `voodoo3-game.conf`, the built-in Windows 98 SE, a Voodoo3
  drawn in software (checked at every stop), `pentium_ii`, 64 MB. 150000
  cycles, from 1999-06-01 12:00:00.
- **What it reaches:** the game draws each frame itself into a
  DirectDraw surface it locks in the card's memory, at 800x600 with 8
  bits, and flips. The credits fill the screen byte by byte, the loop
  #1278 and #1329 were about. The named answers are `activity.flips`,
  `video.voodoo.gpu_2d.direct_grants` and `dynrec.calls`' `dev` and
  `fallback`: `dev` goes from 1.25 million at 106 s to 3.48 million at
  130 s. The sound is on until the game quits, which stops every
  DirectSound buffer: the peak is 0 at 120 and 130 s.
- **Limits:** the clicks are at fixed places and emulated times, so a
  build that changes how fast the game loads can send one to another
  screen: look at the pictures. The fight goes on at 90 and 100 s, and
  its outcome isn't checked. The run writes the mission's map, about
  30 MB, into its overlay. A deterministic run draws the Voodoo3 in
  software, so the scene doesn't reach the OpenGL renderer's handling of
  stores into a locked surface, which #1329 is about.

### Results

Build: main at f4c8e5f1, going by the commit that is built into the
program. The log saved with the build shows all 22 of the workspace's
packages compiled from one checkout of that commit, and none reused.
Three runs gave the same results, two with the runner at b2e721b8 and
one at f9a0b3d4. The runner sets `RUST_DOS_VOODOO_THREADS` to `0`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 30000 | 30000000003 | 4493860171 | none | `2f2abfcedd691090d518cdf462210846` | 27131 |
| 36000 | 36000000003 | 5393066835 | none | `16d2d641f3f8d441f14eee06b3a5042d` | 24435 |
| 42000 | 42000000010 | 5416625802 | `bbd5173f52abe9123c96632f9546ded3` | `971e08705d3fb03f9ab37af2fd862ac5` | 7771 |
| 45000 | 45000000010 | 5428392045 | none | `da75585890d82fd63a964ecac733423f` | 14268 |
| 50000 | 50000000010 | 5439077704 | `ca617fc2a7c06d29f5eedaca797c8503` | `13a3e92d99f16c445d10215ebbae6ef0` | 30955 |
| 80000 | 80000000010 | 7891159822 | `bd1d85d3ff79ee57175e3beb68fa6e35` | `2427ada6d96a82b8a0f31f73df461632` | 32768 |
| 90000 | 90000000010 | 8461929984 | `826686e1634513d6b80f332dd210f33c` | `25ca8d6a34515d28dbf5fe3fc9ade997` | 32768 |
| 100000 | 100000000010 | 9059558732 | `64530b6690fe70a14cb3989c9f371f5c` | `e78f854ae250c4355127299cf8078480` | 30680 |
| 106000 | 106000000010 | 9128112590 | `59eac370d6b08d924177994af1775465` | `b919852720a19fa1658694a574a1c54c` | 11299 |
| 112000 | 112000000003 | 10012433467 | none | `cdf2517ecfa2cb730342688a05358c8f` | 15211 |
| 120000 | 120000000003 | 11212417227 | `3cd58a70a521b7fe13a51b1b75db4fa7` | `87392782e839de59f4972a1d428ef207` | 0 |
| 130000 | 130000000003 | 12712396843 | `01ccf6675fc7fc2e2c42b480e5e356c3` | `09639a7a720aac710743abfd7b2c0692` | 0 |
