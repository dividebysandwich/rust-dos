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
- `--arg disc2=FILE` and `--arg disc1=FILE` are the two cue sheets.
  D: is a CD drive with disc 2 in it from power-on, as the game needs,
  and disc 1 next in its list.

`files.json` gives the XXH3-128 of `deep6.exe`, of the Bink and Miles
libraries beside it that it loads (`binkw32.dll` and `Mss32.dll`), and
of both discs' cue sheets and bin files. `voodoo3.conf` runs the game
on the built-in Windows 98 SE with `svga_voodoo3`, `pentium_ii` and
128 MB.

## Scene: skills

```sh
python fixtures/run.py fixtures/wizards-and-warriors/skills.plan.json \
    --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
    --arg installed=DIR --arg disc1=FILE --arg disc2=FILE
```

- **What it runs:** the game from power-on, at 150000 cycles from
  2000-06-01 12:00:00. Escape at 45 s ends the intro film. At 60 s the
  pointer is moved far up and left, where the game stops it at the
  corner, and every later click moves it from there by relative
  motion, as the game reads the mouse through DirectInput. The plan
  starts the game, goes into the Town Inn of Valeia and makes a human
  male warrior: his clan, gender, likeness and role, five points on
  Strength, and on the Skills page it moves onto Sword at 131 s, clicks
  it at 133 s and clicks Shield at 135 s. The shots at 133, 135 and
  137 s show each step. Summed from the corner at (0, 0), the moves aim
  at (318, 302) at 61 s, (430, 155) at 80 s, (28, 228) at 90 s,
  (160, 195) at 97 s, (280, 245) at 102 s, (160, 192) at 107 s,
  (200, 245) at 112 s, (200, 292) from 117 to 123 s, (82, 265) at
  125 s, (140, 189) at 131 and 133 s and (140, 308) at 135 s. Stops
  save the picture of each screen.
- **What it reaches:** the game's DirectDraw 16-bit screens, its
  software-drawn 3D figure of the character, Bink's intro film and
  DirectInput's buffered mouse. On the Skills page the hover text and
  the Sword skill's mark show that the game took the pointer's place
  and the click.
- **Limits:** the input is at fixed times, with no wait. A change that
  moves a screen later sends the clicks to the one before it. The
  character's attributes are rolled at random, so they show what the
  run did, not a fixed sheet.

### Results

Release build of main `e40e9acec42788ea8e55557d5aeeab7ecb0f79a1`. The
program's XXH3-128 is `b59bcbdede3a555a969307239b600232`.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 45000 | 45000000010 | 6358288482 | none | `981e0ade8885720ca57549fda7925845` | 32768 |
| 60000 | 60000000003 | 8591357203 | `c18dc1475d44c0d11ea4b3e75e9e0b6b` | `2e98f24fef921f86de663dcf5410f54d` | 19239 |
| 61000 | 61000000003 | 8740410866 | none | `2e98f24fef921f86de663dcf5410f54d` | 6682 |
| 80000 | 80000000003 | 11546065421 | `b8cf7e4dc919340ab7f9a8452a89a5f9` | `2e98f24fef921f86de663dcf5410f54d` | 15250 |
| 90000 | 90000000003 | 13023325891 | `6ba41ae5612a1845ab062b8278b77542` | `2e98f24fef921f86de663dcf5410f54d` | 21993 |
| 97000 | 97000000003 | 14062837207 | `e959c952bde3522eb17496407469748f` | `2e98f24fef921f86de663dcf5410f54d` | 18223 |
| 102000 | 102000000003 | 14806889204 | `03d080bbe23dad75c9fbbfacdefdd4bb` | `2e98f24fef921f86de663dcf5410f54d` | 15188 |
| 107000 | 107000000003 | 15550929776 | `7edcf023a81487beb8b804192ed2c91b` | `2e98f24fef921f86de663dcf5410f54d` | 13936 |
| 112000 | 112000000003 | 16294990919 | `58b32bdbb633af63a5974b624f9eb78d` | `2e98f24fef921f86de663dcf5410f54d` | 15156 |
| 117000 | 117000000003 | 16845792461 | `59c94cc9bc0d2e770c3d0d188a0a40f5` | `2e98f24fef921f86de663dcf5410f54d` | 17250 |
| 118500 | 118500000003 | 16999294250 | none | `2e98f24fef921f86de663dcf5410f54d` | 13118 |
| 120000 | 120000000003 | 17152694742 | none | `2e98f24fef921f86de663dcf5410f54d` | 10824 |
| 121500 | 121500000003 | 17306219867 | none | `2e98f24fef921f86de663dcf5410f54d` | 12181 |
| 123000 | 123000000003 | 17474895079 | none | `2e98f24fef921f86de663dcf5410f54d` | 14792 |
| 125000 | 125000000003 | 17700819278 | `0b98bb00089a8e49075b3c678d9ed8bb` | `2e98f24fef921f86de663dcf5410f54d` | 11179 |
| 131000 | 131000000003 | 18454807428 | `736a8ab4e2bee9895538428f20ede083` | `2e98f24fef921f86de663dcf5410f54d` | 23219 |
| 133000 | 133000000003 | 18703908543 | `aa1c704ae96be56cbd7da72ae236795c` | `2e98f24fef921f86de663dcf5410f54d` | 15924 |
| 135000 | 135000000003 | 18952589158 | `d71a4b8702b6b63da6590d4294d465ba` | `2e98f24fef921f86de663dcf5410f54d` | 15086 |
| 137000 | 137000000003 | 19201628370 | `882c7b2f9d5e515a38b95b0636c1053c` | `2e98f24fef921f86de663dcf5410f54d` | 18100 |
