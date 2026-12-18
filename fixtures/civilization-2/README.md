# Sid Meier's Civilization II (1996)

## Release and setup

The CD, installed with its own setup on the built-in Windows 98 SE,
which also installed Video for Windows 1.1e. `C:\MPS\CIV2\CIV2.EXE` is
the game, a 16-bit Windows program. Its version is unknown: it isn't
checked beyond the hashes in `files.json`, which has the XXH3-128 of
`CIV2.EXE`, `CIV2ART.DLL`, `INTRO.DLL`, the install's `REGISTRY.REG` and
the disc. Nothing else in the install is checked, so another install can
give other results.

- `--arg game=DIR` is the installed C: drive's folder, with `MPS\CIV2`,
  `WINDOWS` and `REGISTRY.REG`. It is C: in the machine, with an
  overlay.
- `--arg disc=FILE` is the CUE sheet of the CD, which is D:.

## Scene: load-dialog

    python fixtures/run.py fixtures/civilization-2/load-dialog.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `CIV2.EXE` from power-on, with the input of
  `civilopedia` up to the main menu at 130 s (the language dialog, the
  heralds, the intro film). At 130 s a click on Load a Game, then OK.
- **Setup:** as `civilopedia`.
- **What it reaches:** COMMDLG's GetOpenFileName, the old-style file
  dialog of a Win16 program, with a filter of its own ("Save Files
  (*.SAV)") and no custom filter. The dialog, with `tutorial.sav` in its
  list, is open at 136 s.
- **Limits:** the input is at fixed times, with no waits. No game is
  loaded, and the file type box isn't opened.

## Scene: civilopedia

    python fixtures/run.py fixtures/civilization-2/civilopedia.plan.json \
        --setup game --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `CIV2.EXE` from power-on, with this input:

  | Time (s) | Input |
  |---|---|
  | 20 | OK in the language dialog |
  | 26, 27 | the heralds on, OK (the first run of the install) |
  | 30 to 128 | none: the intro film with sound, then the main menu |
  | 130 to 175 | Start a New Game, a small world, the defaults, the Romans |
  | 181, 183 | the Civilopedia's Military Units |
  | 200, 206 | Archers, then Exit |
  | 212 | `b`: the dialog that founds a city |

  A click moves the pointer, then clicks there.
- **Setup:** `game.conf`, the built-in Windows 98 SE on the default
  `svga` (checked at every stop), `pentium`, 32 MB. 150000 cycles, from
  1996-06-01 12:00:00.
- **What it reaches:** the intro film (Indeo 4 at 8 bits, with its
  sound), the dialogs of a new game, the first turn's map at 180 s, the
  Civilopedia's Archers page at 206 s, and the dialog that names the
  first city at 216 s.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 20000 | 20000000003 | 2998982009 | `cb7241d1a094d5c2492620dff53ddc53` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 0 |
| 26000 | 26000000003 | 3896746162 | `ee2b665c902c3a411773d5bef3b7761d` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 0 |
| 27000 | 27000000003 | 4046522950 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 0 |
| 100000 | 100000000003 | 13283657944 | `6fdbbfc0f9ab5952faf766abcf5c173b` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 130000 | 130000000003 | 17329628524 | `f2de706cb1fbd53139552835e0f1cc58` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 29952 |
| 134000 | 134000000003 | 17925990966 | `d86dcf5618b55f8b070d8c80c5054c4d` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 135000 | 135000000003 | 18075816730 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 16232 |
| 139000 | 139000000003 | 18671268319 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 142000 | 142000000003 | 19116559485 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 145000 | 145000000003 | 19562003090 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 148000 | 148000000003 | 20007727068 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 151000 | 151000000003 | 20453549269 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 154000 | 154000000003 | 20898263100 | `87a78e359d4bda505050db22c986aacc` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 157000 | 157000000003 | 21343162596 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 160000 | 160000000003 | 21788735771 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 165000 | 165000000003 | 22532973541 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 170000 | 170000000003 | 23278619475 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 32768 |
| 175000 | 175000000003 | 24023941208 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 9345 |
| 180000 | 180000000003 | 24772806214 | `72ad7ca00ab0e8d469f54047aa94066e` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 9585 |
| 181000 | 181000000003 | 24922605796 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 6489 |
| 183000 | 183000000010 | 24928741163 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 8109 |
| 200000 | 200000000003 | 27449205591 | `ce36e7fefcbdcb960051d6f4ba802bad` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 10224 |
| 206000 | 206000000003 | 28338927521 | `a65bdd2f6be7e64100549b28ef144c82` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 10605 |
| 212000 | 212000000003 | 29234648124 | none | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 9902 |
| 216000 | 216000000003 | 29834259685 | `1736f260204804caf19bcdac3f809171` | `4bb5cc2d0e6e989b44482d6ac5be35e7` | 9985 |
