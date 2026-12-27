# Wizards & Warriors (2000)

## Release and setup

The European budget release on the Xplosiv label, on two CDs: disc 1,
the install disc (one Mode 2 track), and disc 2, the key disc, which
the game asks for while it runs (a Mode 1 data track and an audio
track). Each disc is a set of bin files with a cue sheet; the sheets
used are these, with the bin files next to them:

```
FILE "Wizards & Warriors (Europe) (Disc 1) (Install Disc) (Xplosiv).bin" BINARY
  TRACK 01 MODE2/2352
    INDEX 01 00:00:00
```

```
FILE "WWKEY0C (Track 1).bin" BINARY
  TRACK 01 MODE1/2352
    INDEX 01 00:00:00
FILE "WWKEY0C (Track 2).bin" BINARY
  TRACK 02 AUDIO
    INDEX 00 00:00:00
    INDEX 01 00:02:00
```

It was installed on the built-in Windows 98 SE with disc 1's
`SETUP.EXE`: Minimum Install, the default folder
`C:\Program Files\Activision\WizardsWarriors`. Keep the C: folder as
setup leaves it, before the game's first start. No patch is applied.
The game's version is unknown: `deep6.exe` has no version resource.

- `--arg installed=DIR` is that C: folder, with `Program Files`,
  `WINDOWS` and `REGISTRY.REG`. The runner writes through an overlay.
- `--arg disc2=FILE` is disc 2's cue sheet. D: is a CD drive with disc
  2 in it from power-on, as the game needs. The scene doesn't read disc
  1, which only setup uses.

`files.json` gives the XXH3-128 of `deep6.exe`, of the Bink and Miles
libraries beside it that it loads (`binkw32.dll` and `Mss32.dll`), and
of disc 2's cue sheet and bin files. `voodoo3.conf` runs the game on
the built-in Windows 98 SE with `svga_voodoo3`, `pentium_ii` and 128 MB.

## Scene: skills

```sh
python fixtures/run.py fixtures/wizards-and-warriors/skills.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc2=FILE
```

- **What it runs:** the game from power-on, at 150000 cycles from
  2000-06-01 12:00:00. Escape at 45 s ends the intro film. At 60 s the
  pointer is moved far up and left, where the game stops it at the
  corner, and every later click moves it from there by relative
  motion, as the game reads the mouse through DirectInput. Summed from
  the corner at (0, 0), the clicks aim at (318, 302) on the menu's
  Start, (430, 155) on the Town Inn, and (28, 228) on the inn's button
  that makes a character. Each of these waits for the picture the
  click before it leads to (`wait_frame`), the menu, the town and the
  inn, and comes 500 ms after it: those screens are still, and come
  after loads. Character creation's screens show the character's
  figure moving, so their input comes at fixed times after the inn's
  picture: a human male warrior, his clan at (160, 195) after 7.5 s,
  gender (280, 245) after 12.5 s, likeness (160, 192) after 17.5 s and
  role (200, 245) after 22.5 s, five points on Strength at (200, 292)
  from 27.5 to 33.5 s, and Continue at (82, 265) after 35.5 s. On the
  Skills page the pointer moves onto Sword at (140, 189) after 41.5 s,
  clicks it after 43.5 s and clicks Shield at (140, 308) after
  45.5 s. Stops save the picture of each screen.
- **What it reaches:** the game's DirectDraw 16-bit screens, its
  software-drawn 3D figure of the character, Bink's intro film and
  DirectInput's buffered mouse. On the Skills page the hover text and
  the Sword and Shield skills' marks show that the game took the
  pointer's place and the clicks. The answers are the adapter, the
  number of copies to the screen (`activity.copies`), CD audio, the
  program and DirectDraw's mode.
- **Limits:** character creation's input is at fixed times after the
  inn's picture; a build that is slower there sends a click to the
  screen before. The character's attributes are rolled at random, so
  they show what the run did, not a fixed sheet.

### Results

Release build of main `e40e9acec42788ea8e55557d5aeeab7ecb0f79a1`. The
program's XXH3-128 is `b59bcbdede3a555a969307239b600232`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 45000 | 45000000010 | 6358288482 | none | `18f1cfcf275e88c2b0b2bfaedd5eda6b` | 32768 |
| 60000 | 60000000003 | 8591357203 | none | `c20679ed961a523e0ea5d5add84bee91` | 19239 |
| menu+500 | 60520000003 | 8668850281 | `b263cdb69ed68b4f773f6df31868f49e` | `c20679ed961a523e0ea5d5add84bee91` | 6038 |
| town+500 | 64800000003 | 9280192445 | `b8cf7e4dc919340ab7f9a8452a89a5f9` | `c20679ed961a523e0ea5d5add84bee91` | 11353 |
| inn+500 | 65960000003 | 9439366627 | `6ba41ae5612a1845ab062b8278b77542` | `8dd3a883d4b6c91da4ccb2d2bd3af7ae` | 9467 |
| inn+7500 | 72960000003 | 10478892886 | `e959c952bde3522eb17496407469748f` | `2a93224ab50f41fe2cea4207911a72b3` | 13198 |
| inn+12500 | 77960000003 | 11222954597 | `03d080bbe23dad75c9fbbfacdefdd4bb` | `2a93224ab50f41fe2cea4207911a72b3` | 15250 |
| inn+17500 | 82960000003 | 11966986665 | `7edcf023a81487beb8b804192ed2c91b` | `2a93224ab50f41fe2cea4207911a72b3` | 16790 |
| inn+22500 | 87960000003 | 12711049779 | `58b32bdbb633af63a5974b624f9eb78d` | `2a93224ab50f41fe2cea4207911a72b3` | 20324 |
| inn+27500 | 92960000203 | 13261728292 | `59c94cc9bc0d2e770c3d0d188a0a40f5` | `2a93224ab50f41fe2cea4207911a72b3` | 31428 |
| inn+29000 | 94460000003 | 13414976015 | none | `2a93224ab50f41fe2cea4207911a72b3` | 12287 |
| inn+30500 | 95960000003 | 13568362140 | none | `2a93224ab50f41fe2cea4207911a72b3` | 11764 |
| inn+32000 | 97460000003 | 13722053266 | none | `2a93224ab50f41fe2cea4207911a72b3` | 18223 |
| inn+33500 | 98960000256 | 13890736271 | none | `2a93224ab50f41fe2cea4207911a72b3` | 20814 |
| inn+35500 | 100960000003 | 14116398176 | `0b98bb00089a8e49075b3c678d9ed8bb` | `2a93224ab50f41fe2cea4207911a72b3` | 13663 |
| inn+41500 | 106960000210 | 14870432608 | `182665d504a2b93f55c0c71c260589b7` | `2a93224ab50f41fe2cea4207911a72b3` | 17845 |
| inn+43500 | 108960000003 | 15119474938 | `4fde32d819461a43b315af6dfa2400c7` | `2a93224ab50f41fe2cea4207911a72b3` | 14887 |
| inn+45500 | 110960000003 | 15368107977 | `5e912e8c674df72f3ef79d86dcb6ff4a` | `fa6e25811c7b4f9821a0cd80938f6375` | 14784 |
| inn+47500 | 112960000003 | 15617123453 | `9d4c569627e0f7e5acff7fcaa8b7acf9` | `f5e6824c4359124f689403074c742b4b` | 15156 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| menu | wait_frame | 60020000003 | 8594308306 | 10 |
| town | wait_frame | 64300000143 | 9205937186 | 3670 |
| inn | wait_frame | 65460000003 | 9364826355 | 550 |
