# Star Wars: Yoda Stories

## Release and setup

The 1997 CD (LucasArts), installed by the CD's own setup on the built-in
Windows 98 SE with its default choices. No patch is applied. The game's
version wasn't confirmed. `files.json` gives the XXH3-128 of `YODESK.EXE`,
its data file `YODESK.DTA`, the two DLLs it ships, `WAVEMIX.INI`, the game's
`Yodesk.ini` and the install's `REGISTRY.REG`, and has `savegame.wld`, the
world that save-load saves, as absent.

- `--arg installed=DIR` is the folder the setup installed to C:, with
  `Program Files\LucasArts\Yoda`, the `WINDOWS` folder and the
  `REGISTRY.REG` of the built-in Windows that ran the setup. It is C: in the
  machine, with an overlay. The game hasn't run from it: the game writes
  `WINDOWS\Yodesk.ini` as it starts, and the setup leaves that file empty,
  as `files.json` has it.

The game runs from C: and doesn't read the CD, so the scenes mount none.

Both scenes use `svga.conf`: the built-in Windows 98 SE on the default
Super VGA card, `svga` (checked at every stop by `video.adapter`), a
Pentium and 32 MB, with `[autoexec]` starting `YODESK.EXE` from its
folder. 100000 cycles, from 1997-06-01 12:00:00. The named answers are
the picture's width, height and depth and the instruction count; each
stop also saves the sound's peak.

A new world's map depends on the game's random numbers, so the scenes rely
on the fixed start time and cycles. A build that changes what the game sees
before it makes the world can give another map. If the picture of the
arrival changes, the wait "arrival" isn't met, and the run ends as
incomplete when the wait times out, 64 s after power-on. Otherwise the walks
end elsewhere: look at the pictures.

## Scene: dagobah

    python fixtures/run.py \
        fixtures/star-wars-yoda-stories/dagobah.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `YODESK.EXE` from power-on. The game starts a new
  world at once: the X-wing lands on Dagobah ("landing", 4 s) and Luke
  says that Yoda must be around. The plan waits for that picture, the
  speech bubble in the game's window ("arrival", a `wait_frame`), and
  1 s later clicks the bubble's button, which closes it, and holds the
  Right arrow for 2.5 s. Luke walks off the screen to the east. Then
  Up for 4 s, which walks him into the zone to the north, and Left for
  2 s, into the zone to the west. The stops are at 1, 5, 10 and 13 s
  after "arrival".
- **What it reaches:** the game's window drawn with GDI, its tiles,
  sprites and the speech bubble; keys held down for walking; the zone
  changes that redraw the whole view; WaveMix's sound through WINMM.
- **Limits:** it doesn't reach Yoda's hut, talk to anyone or use an
  item.

## Scene: save-load

    python fixtures/run.py \
        fixtures/star-wars-yoda-stories/save-load.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** the same start as dagobah, to the walk east
  ("before-save"). Then Ctrl+S (File, Save World): the Save As dialog
  shows `savegame` in the Yoda folder ("save-dialog"), and Enter saves
  `savegame.wld` ("saved"). Up for 4 s walks Luke into another zone
  ("moved"). Ctrl+L, Load World, asks whether to discard the current
  world ("discard-question"), Enter answers Yes, and the Open dialog
  lists `savegame.wld` ("open-dialog"). The plan types `savegame`, the
  name Save World offered, over the selected `*.wld` and presses Enter.
  The dialog adds the game's default extension `wld` (`lpstrDefExt`)
  before it checks that the file is there, as Windows 98 SE's does
  (fixtures/probe-file-dialog-defext), and the game is back in the zone
  it saved, with Luke where he was ("loaded").
- **What it reaches:** COMDLG32's Explorer-style dialogs,
  `GetSaveFileNameA` and `GetOpenFileNameA` once each, a message box,
  and the world file written to the overlay and read back.
- **Limits:** "loaded" and "saved" differ in the mouse pointer's place and
  in a few single pixels scattered over the view. A build before #3951's
  fix checked that the file was there before it added the extension, so
  `savegame` got "File not found", and "loaded" shows that message in
  front of the Open dialog.

## Results

dagobah: main at 27ed7004c (XXH3-128 of the program
`4b06cac7e911c9734bacf956c789c63f`), with the runner at bc83f6175.
save-load: #4030's branch at b1eca21c2 (XXH3-128 of the program
`8345aac842dd82463f99ed64c79a1551`), with its runner. Each plan ran
twice on its build, and `compare.py --repeat` found the runs identical:
the same pictures, answers, audio peaks, instruction counts and the
wait met at the same time. On main at aca3a546e, save-load gives the
same results up to "loaded", where the Open dialog shows "File not
found".

The wait "arrival", the same in both scenes:

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| arrival | wait_frame | 5470000010 | 323832548 | 1460 |

dagobah:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000000 | 183744725 | `b901e0baefa2e50eb3f25c8adbc78060` | `e9550dff4fee21e57ecb230c3701e3cd` | 32768 |
| arrival+1000 | 6470000010 | 323840646 | `f898a947c9c5f228ee56318180ca08fd` | `a12d88336b7bc71d4678e1c07e3e4ccb` | 32768 |
| arrival+5000 | 10470000010 | 418627457 | `600978678495dd8c66f8dbae1249f876` | `2e2050e5ba5e54dda808c16c56729fba` | 29157 |
| arrival+10000 | 15470000010 | 421573755 | `a4e5fd4892a7bd177d7b675814a77d0b` | `2b837bf5cee6e335d66eeeeb6603f845` | 32512 |
| arrival+13000 | 18470000010 | 514860261 | `c5f8f742eca085d9df4cd0d85acd36a6` | `e74d83144f6af9142c00e47e7a0965d6` | 15662 |

save-load:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 4000 | 4000000000 | 183744725 | none | `e9550dff4fee21e57ecb230c3701e3cd` | 32768 |
| arrival+1000 | 6470000010 | 323840646 | `f898a947c9c5f228ee56318180ca08fd` | `a12d88336b7bc71d4678e1c07e3e4ccb` | 32768 |
| arrival+5000 | 10470000010 | 418627457 | `600978678495dd8c66f8dbae1249f876` | `2e2050e5ba5e54dda808c16c56729fba` | 29157 |
| arrival+7000 | 12470000010 | 418814589 | `9b390a801b52434623cff1dcf1049e22` | `0b242a9170d1902e24ce76b1ed1088b1` | 19465 |
| arrival+9000 | 14470000010 | 419531482 | `16ccec1bd870bdf1fa80517960398662` | `947ec14fac4765631cb35faa881120a4` | 13407 |
| arrival+14000 | 19470000010 | 422515607 | `00e919254bf4b146c60905b5febbc94f` | `73414dd572783d7b27aab84d77e2436e` | 32512 |
| arrival+16000 | 21470000010 | 422638903 | `c8c016a3b60822e92b81c0fe9094bb0d` | `1db1abf3d5af6cd5a445ed0ff0991ed8` | 3802 |
| arrival+18000 | 23470000010 | 422858574 | `69838e7d4586c9d86a69e6e5f9aa6f5c` | `a690b3ea92916ad3e0363bb928ae19cc` | 3604 |
| arrival+21000 | 26470000010 | 502238768 | `009c25818e6fed35ca98b6b20ab03ce1` | `28eea9606e972887cb8a67ffb23da470` | 31511 |
